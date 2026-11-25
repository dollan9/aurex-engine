#![forbid(unsafe_code)]

use crate::registry::PropertyValue;
use aurex_core::EntityUuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;

/// Default maximum number of undrained events buffered in [`EventBus`] before overflow protection triggers.
pub const DEFAULT_MAX_PENDING_EVENTS: usize = 4_096;

/// Default maximum number of drained events retained in the [`EventBus`] ring-buffer history.
pub const DEFAULT_MAX_EVENT_HISTORY: usize = 4_096;

/// Structured event published through the engine event bus for systems, Blueprints, and scripts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineEvent {
    pub event_name: String,
    pub source_entity: Option<EntityUuid>,
    pub target_entity: Option<EntityUuid>,
    pub payload: BTreeMap<String, PropertyValue>,
    pub sim_tick: u64,
}

/// Overflow behavior applied by [`EventBus::emit`] when the pending queue reaches `max_pending`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventOverflowPolicy {
    /// Evict the oldest pending event in O(1) (`VecDeque::pop_front`) so the newest event is admitted.
    #[default]
    DropOldest,
    /// Drop the incoming event and preserve all earlier queued events in FIFO order.
    DropNewest,
}

/// Backpressure error returned by [`EventBus::try_emit`] when the pending queue is at capacity.
#[derive(Debug, Clone, PartialEq)]
pub struct EventQueueFullError {
    /// The rejected event returned intact to the caller.
    pub event: EngineEvent,
    /// Active pending queue capacity ceiling when backpressure triggered.
    pub max_pending: usize,
}

impl fmt::Display for EventQueueFullError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "EventBus pending queue is full (max_pending = {}) while emitting '{}'",
            self.max_pending, self.event.event_name
        )
    }
}

impl std::error::Error for EventQueueFullError {}

/// Bounded in-memory FIFO event queue and ring-buffer history flushed per simulation/frame tick.
#[derive(Debug, Clone)]
pub struct EventBus {
    pending: VecDeque<EngineEvent>,
    history: VecDeque<EngineEvent>,
    max_pending: usize,
    max_history: usize,
    overflow_policy: EventOverflowPolicy,
    record_history: bool,
    dropped_pending_count: u64,
    rejected_pending_count: u64,
    total_drained_count: u64,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_EVENT_HISTORY)
    }
}

impl EventBus {
    /// Creates an [`EventBus`] retaining up to `max_history` drained events and bounding pending
    /// events to `max_history.max(DEFAULT_MAX_PENDING_EVENTS)`.
    #[must_use]
    pub fn new(max_history: usize) -> Self {
        Self::with_limits(max_history.max(DEFAULT_MAX_PENDING_EVENTS), max_history)
    }

    /// Creates an [`EventBus`] with explicit bounds on both `max_pending` and `max_history`.
    #[must_use]
    pub fn with_limits(max_pending: usize, max_history: usize) -> Self {
        Self {
            pending: VecDeque::new(),
            history: VecDeque::new(),
            max_pending,
            max_history,
            overflow_policy: EventOverflowPolicy::DropOldest,
            record_history: true,
            dropped_pending_count: 0,
            rejected_pending_count: 0,
            total_drained_count: 0,
        }
    }

    /// Builder-style override for the overflow policy used by [`Self::emit`].
    #[must_use]
    pub fn with_overflow_policy(mut self, policy: EventOverflowPolicy) -> Self {
        self.overflow_policy = policy;
        self
    }

    /// Builder-style toggle for whether drained events are cloned into the history ring buffer.
    #[must_use]
    pub fn with_history_recording(mut self, enabled: bool) -> Self {
        self.record_history = enabled;
        self
    }

    /// Updates the overflow policy applied when [`Self::emit`] encounters a full pending queue.
    pub fn set_overflow_policy(&mut self, policy: EventOverflowPolicy) {
        self.overflow_policy = policy;
    }

    #[must_use]
    pub fn overflow_policy(&self) -> EventOverflowPolicy {
        self.overflow_policy
    }

    /// Enables or disables copying drained events into the history ring buffer.
    pub fn set_record_history(&mut self, enabled: bool) {
        self.record_history = enabled;
    }

    #[must_use]
    pub fn records_history(&self) -> bool {
        self.record_history
    }

    /// Updates the pending queue bound, immediately evicting excess items according to
    /// [`Self::overflow_policy`] and reclaiming oversized backing storage.
    pub fn set_max_pending(&mut self, max_pending: usize) {
        self.max_pending = max_pending;
        if self.pending.len() > max_pending {
            let overflow = self.pending.len() - max_pending;
            match self.overflow_policy {
                EventOverflowPolicy::DropOldest => {
                    self.pending.drain(..overflow);
                }
                EventOverflowPolicy::DropNewest => {
                    self.pending.truncate(max_pending);
                }
            }
            self.dropped_pending_count = self.dropped_pending_count.saturating_add(overflow as u64);
        }
        let shrink_threshold = max_pending.saturating_mul(2).max(64);
        if self.pending.capacity() > shrink_threshold {
            self.pending.shrink_to(max_pending);
        }
    }

    /// Updates the history ring-buffer bound, immediately evicting oldest excess entries in O(1)
    /// and reclaiming oversized backing storage.
    pub fn set_max_history(&mut self, max_history: usize) {
        self.max_history = max_history;
        if self.history.len() > max_history {
            let overflow = self.history.len() - max_history;
            self.history.drain(..overflow);
        }
        let shrink_threshold = max_history.saturating_mul(2).max(64);
        if self.history.capacity() > shrink_threshold {
            self.history.shrink_to(max_history);
        }
    }

    /// Enqueues `event` onto the pending FIFO queue, applying [`Self::overflow_policy`] if full.
    pub fn emit(&mut self, event: EngineEvent) {
        if self.max_pending == 0 {
            self.dropped_pending_count = self.dropped_pending_count.saturating_add(1);
            return;
        }
        if self.pending.len() >= self.max_pending {
            match self.overflow_policy {
                EventOverflowPolicy::DropOldest => {
                    let _ = self.pending.pop_front();
                    self.dropped_pending_count = self.dropped_pending_count.saturating_add(1);
                }
                EventOverflowPolicy::DropNewest => {
                    self.dropped_pending_count = self.dropped_pending_count.saturating_add(1);
                    return;
                }
            }
        }
        self.pending.push_back(event);
    }

    /// Enqueues `event` if spare capacity exists in the pending queue, or returns backpressure
    /// error [`EventQueueFullError`] without dropping existing or incoming events.
    pub fn try_emit(&mut self, event: EngineEvent) -> Result<(), EventQueueFullError> {
        if self.pending.len() >= self.max_pending {
            self.rejected_pending_count = self.rejected_pending_count.saturating_add(1);
            return Err(EventQueueFullError {
                event,
                max_pending: self.max_pending,
            });
        }
        self.pending.push_back(event);
        Ok(())
    }

    /// Pops the oldest pending event in O(1) and records it into history when enabled.
    pub fn pop_pending(&mut self) -> Option<EngineEvent> {
        let ev = self.pending.pop_front()?;
        self.record_history_one(&ev);
        self.total_drained_count = self.total_drained_count.saturating_add(1);
        Some(ev)
    }

    /// Drains all pending events in FIFO order and updates the bounded history ring buffer in O(1)
    /// per event without front-shifting.
    pub fn drain_pending(&mut self) -> Vec<EngineEvent> {
        if self.pending.is_empty() {
            return Vec::new();
        }
        let mut drained = Vec::with_capacity(self.pending.len());
        self.drain_pending_into(&mut drained);
        drained
    }

    /// Drains all pending events in FIFO order by appending them into a caller-supplied `out`
    /// buffer, avoiding per-tick `Vec` allocation when `out` is reused across frames.
    pub fn drain_pending_into(&mut self, out: &mut Vec<EngineEvent>) -> usize {
        let count = self.pending.len();
        if count == 0 {
            return 0;
        }
        let start = out.len();
        out.reserve(count);
        out.extend(self.pending.drain(..));
        self.record_history_batch(&out[start..]);
        self.total_drained_count = self.total_drained_count.saturating_add(count as u64);
        count
    }

    /// Drains at most `max_events` from the front of the pending queue in O(`drained`) time while
    /// leaving any remaining events queued in FIFO order without shifting them.
    pub fn drain_up_to(&mut self, max_events: usize) -> Vec<EngineEvent> {
        let take = max_events.min(self.pending.len());
        if take == 0 {
            return Vec::new();
        }
        let drained: Vec<EngineEvent> = self.pending.drain(..take).collect();
        self.record_history_batch(&drained);
        self.total_drained_count = self.total_drained_count.saturating_add(take as u64);
        drained
    }

    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    #[must_use]
    pub fn is_pending_empty(&self) -> bool {
        self.pending.is_empty()
    }

    #[must_use]
    pub fn is_pending_full(&self) -> bool {
        self.pending.len() >= self.max_pending
    }

    #[must_use]
    pub fn max_pending(&self) -> usize {
        self.max_pending
    }

    #[must_use]
    pub fn remaining_pending_capacity(&self) -> usize {
        self.max_pending.saturating_sub(self.pending.len())
    }

    #[must_use]
    pub fn pending_allocated_capacity(&self) -> usize {
        self.pending.capacity()
    }

    #[must_use]
    pub fn pending_queue(&self) -> &VecDeque<EngineEvent> {
        &self.pending
    }

    #[must_use]
    pub fn history(&self) -> &VecDeque<EngineEvent> {
        &self.history
    }

    /// Rotates the internal history `VecDeque` if wrapped and returns a single contiguous slice.
    pub fn history_contiguous(&mut self) -> &[EngineEvent] {
        self.history.make_contiguous()
    }

    #[must_use]
    pub fn history_count(&self) -> usize {
        self.history.len()
    }

    #[must_use]
    pub fn max_history(&self) -> usize {
        self.max_history
    }

    #[must_use]
    pub fn history_allocated_capacity(&self) -> usize {
        self.history.capacity()
    }

    /// Total events dropped by [`Self::emit`] or [`Self::set_max_pending`] due to capacity bounds.
    #[must_use]
    pub fn dropped_pending_count(&self) -> u64 {
        self.dropped_pending_count
    }

    /// Total [`Self::try_emit`] calls rejected due to backpressure (`pending` at capacity).
    #[must_use]
    pub fn rejected_pending_count(&self) -> u64 {
        self.rejected_pending_count
    }

    /// Total events drained via [`Self::pop_pending`], [`Self::drain_pending`],
    /// [`Self::drain_pending_into`], or [`Self::drain_up_to`].
    #[must_use]
    pub fn total_drained_count(&self) -> u64 {
        self.total_drained_count
    }

    /// Clears all undrained events without altering history.
    pub fn clear_pending(&mut self) {
        self.pending.clear();
    }

    /// Clears all retained history entries without altering pending events.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Clears both pending and history queues (e.g., on scene reload or PIE teardown).
    pub fn clear(&mut self) {
        self.pending.clear();
        self.history.clear();
    }

    /// Releases unused heap capacity in both the pending and history ring buffers.
    pub fn shrink_to_fit(&mut self) {
        self.pending.shrink_to_fit();
        self.history.shrink_to_fit();
    }

    fn record_history_one(&mut self, event: &EngineEvent) {
        if !self.record_history || self.max_history == 0 {
            return;
        }
        if self.history.len() >= self.max_history {
            let overflow = self.history.len() + 1 - self.max_history;
            self.history.drain(..overflow);
        }
        self.history.push_back(event.clone());
    }

    fn record_history_batch(&mut self, batch: &[EngineEvent]) {
        if !self.record_history || self.max_history == 0 || batch.is_empty() {
            return;
        }
        if batch.len() >= self.max_history {
            self.history.clear();
            let tail_start = batch.len() - self.max_history;
            let needed = self.max_history.saturating_sub(self.history.capacity());
            if needed > 0 {
                self.history.reserve(needed);
            }
            self.history.extend(batch[tail_start..].iter().cloned());
            return;
        }
        let available = self.max_history - batch.len();
        if self.history.len() > available {
            let evict_count = self.history.len() - available;
            self.history.drain(..evict_count);
        }
        self.history.extend(batch.iter().cloned());
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DEFAULT_MAX_EVENT_HISTORY, DEFAULT_MAX_PENDING_EVENTS, EngineEvent, EventBus,
        EventOverflowPolicy,
    };
    use crate::registry::PropertyValue;
    use std::collections::BTreeMap;

    fn sample_event(seq: u64) -> EngineEvent {
        let mut payload = BTreeMap::new();
        payload.insert("seq".to_string(), PropertyValue::Int(seq as i64));
        EngineEvent {
            event_name: format!("test.event.{seq}"),
            source_entity: None,
            target_entity: None,
            payload,
            sim_tick: seq,
        }
    }

    #[test]
    fn fifo_ordering_across_interleaved_emit_pop_and_partial_drain() {
        let mut bus = EventBus::with_limits(64, 64);
        for seq in 0..20 {
            bus.emit(sample_event(seq));
        }

        for expected in 0..5 {
            let popped = bus.pop_pending();
            assert_eq!(popped.as_ref().map(|e| e.sim_tick), Some(expected));
        }
        assert_eq!(bus.pending_count(), 15);

        let batch = bus.drain_up_to(7);
        let batch_ticks: Vec<u64> = batch.iter().map(|e| e.sim_tick).collect();
        assert_eq!(batch_ticks, (5..12).collect::<Vec<u64>>());
        assert_eq!(bus.pending_count(), 8);

        // Emit more events while head is offset inside VecDeque to exercise wrap-around FIFO order.
        for seq in 20..36 {
            bus.emit(sample_event(seq));
        }
        assert_eq!(bus.pending_count(), 24);

        let rest = bus.drain_pending();
        let rest_ticks: Vec<u64> = rest.iter().map(|e| e.sim_tick).collect();
        assert_eq!(rest_ticks, (12..36).collect::<Vec<u64>>());
        assert!(bus.is_pending_empty());
        assert_eq!(bus.total_drained_count(), 36);

        let hist_ticks: Vec<u64> = bus.history().iter().map(|e| e.sim_tick).collect();
        assert_eq!(hist_ticks, (0..36).collect::<Vec<u64>>());
    }

    #[test]
    fn history_ring_buffer_wraps_cleanly_without_unbounded_reallocation() {
        let mut bus = EventBus::with_limits(64, 16);
        for seq in 0..16 {
            bus.emit(sample_event(seq));
        }
        let first_drained = bus.drain_pending();
        assert_eq!(first_drained.len(), 16);
        assert_eq!(bus.history_count(), 16);

        let steady_capacity = bus.history_allocated_capacity();
        assert!(steady_capacity >= 16);

        let mut next_seq = 16_u64;
        for step in 0..500_u64 {
            let batch_len = ((step % 7) + 1) as usize;
            for _ in 0..batch_len {
                bus.emit(sample_event(next_seq));
                next_seq += 1;
            }
            let drained = bus.drain_pending();
            assert_eq!(drained.len(), batch_len);
            assert_eq!(bus.history_count(), 16);
            assert_eq!(bus.history_allocated_capacity(), steady_capacity);

            let expected_start = next_seq - 16;
            let hist_ticks: Vec<u64> = bus.history().iter().map(|e| e.sim_tick).collect();
            assert_eq!(hist_ticks, (expected_start..next_seq).collect::<Vec<u64>>());
        }

        let contiguous = bus.history_contiguous();
        assert_eq!(contiguous.len(), 16);
        assert_eq!(contiguous[0].sim_tick, next_seq - 16);
        assert_eq!(contiguous[15].sim_tick, next_seq - 1);
    }

    #[test]
    fn batch_drain_larger_than_max_history_retains_only_newest_window() {
        let mut bus = EventBus::with_limits(256, 8);
        for seq in 0..100 {
            bus.emit(sample_event(seq));
        }

        let drained = bus.drain_pending();
        assert_eq!(drained.len(), 100);
        assert_eq!(drained[0].sim_tick, 0);
        assert_eq!(drained[99].sim_tick, 99);

        assert_eq!(bus.history_count(), 8);
        let hist_ticks: Vec<u64> = bus.history().iter().map(|e| e.sim_tick).collect();
        assert_eq!(hist_ticks, (92..100).collect::<Vec<u64>>());
    }

    #[test]
    fn drain_pending_into_reuses_buffer_and_skips_history_when_disabled() {
        let mut bus = EventBus::with_limits(64, 32).with_history_recording(false);
        assert!(!bus.records_history());

        let mut scratch = Vec::with_capacity(32);
        let initial_ptr = scratch.as_ptr();
        let initial_cap = scratch.capacity();

        for round in 0..10_u64 {
            for i in 0..16_u64 {
                bus.emit(sample_event(round * 16 + i));
            }
            let count = bus.drain_pending_into(&mut scratch);
            assert_eq!(count, 16);
            assert_eq!(scratch.len(), 16);
            assert_eq!(scratch[0].sim_tick, round * 16);
            assert_eq!(scratch[15].sim_tick, round * 16 + 15);
            assert_eq!(bus.history_count(), 0);

            scratch.clear();
            assert_eq!(scratch.as_ptr(), initial_ptr);
            assert_eq!(scratch.capacity(), initial_cap);
        }
    }

    #[test]
    fn bounded_pending_drop_oldest_evicts_front_and_tracks_drops() {
        let mut bus = EventBus::with_limits(4, 8);
        assert_eq!(bus.overflow_policy(), EventOverflowPolicy::DropOldest);

        for seq in 0..7 {
            bus.emit(sample_event(seq));
        }

        assert_eq!(bus.pending_count(), 4);
        assert!(bus.is_pending_full());
        assert_eq!(bus.remaining_pending_capacity(), 0);
        assert_eq!(bus.dropped_pending_count(), 3);

        let drained_ticks: Vec<u64> = bus
            .drain_pending()
            .into_iter()
            .map(|e| e.sim_tick)
            .collect();
        assert_eq!(drained_ticks, vec![3, 4, 5, 6]);
    }

    #[test]
    fn bounded_pending_drop_newest_preserves_earlier_events() {
        let mut bus =
            EventBus::with_limits(4, 8).with_overflow_policy(EventOverflowPolicy::DropNewest);

        for seq in 0..7 {
            bus.emit(sample_event(seq));
        }

        assert_eq!(bus.pending_count(), 4);
        assert_eq!(bus.dropped_pending_count(), 3);

        let drained_ticks: Vec<u64> = bus
            .drain_pending()
            .into_iter()
            .map(|e| e.sim_tick)
            .collect();
        assert_eq!(drained_ticks, vec![0, 1, 2, 3]);
    }

    #[test]
    fn try_emit_reports_backpressure_without_losing_event() {
        let mut bus = EventBus::with_limits(2, 4);
        assert!(bus.try_emit(sample_event(10)).is_ok());
        assert!(bus.try_emit(sample_event(20)).is_ok());
        assert!(bus.is_pending_full());

        let rejected = bus.try_emit(sample_event(30));
        assert!(rejected.is_err());
        assert_eq!(bus.rejected_pending_count(), 1);
        assert_eq!(bus.dropped_pending_count(), 0);

        if let Err(err) = rejected {
            assert_eq!(err.max_pending, 2);
            assert_eq!(err.event.sim_tick, 30);
            assert!(err.to_string().contains("max_pending = 2"));

            let first = bus.pop_pending();
            assert_eq!(first.map(|e| e.sim_tick), Some(10));
            assert!(bus.try_emit(err.event).is_ok());
        }

        let remaining: Vec<u64> = bus
            .drain_pending()
            .into_iter()
            .map(|e| e.sim_tick)
            .collect();
        assert_eq!(remaining, vec![20, 30]);
    }

    #[test]
    fn default_and_zero_capacity_edge_cases_are_safe() {
        let mut default_bus = EventBus::default();
        assert_eq!(default_bus.max_pending(), DEFAULT_MAX_PENDING_EVENTS);
        assert_eq!(default_bus.max_history(), DEFAULT_MAX_EVENT_HISTORY);
        default_bus.emit(sample_event(1));
        assert_eq!(default_bus.drain_pending().len(), 1);
        assert_eq!(default_bus.history_count(), 1);

        let mut no_history_bus = EventBus::new(0);
        assert_eq!(no_history_bus.max_history(), 0);
        assert_eq!(no_history_bus.max_pending(), DEFAULT_MAX_PENDING_EVENTS);
        no_history_bus.emit(sample_event(2));
        assert_eq!(no_history_bus.drain_pending().len(), 1);
        assert_eq!(no_history_bus.history_count(), 0);

        let mut zero_bus = EventBus::with_limits(0, 0);
        zero_bus.emit(sample_event(3));
        assert_eq!(zero_bus.pending_count(), 0);
        assert_eq!(zero_bus.dropped_pending_count(), 1);
        assert!(zero_bus.try_emit(sample_event(4)).is_err());
        assert_eq!(zero_bus.rejected_pending_count(), 1);
        assert!(zero_bus.pop_pending().is_none());
        assert!(zero_bus.drain_pending().is_empty());
        assert!(zero_bus.drain_up_to(5).is_empty());
        assert!(zero_bus.history_contiguous().is_empty());
    }

    #[test]
    fn dynamic_limit_shrinking_and_clear_reclaim_capacity() {
        let mut bus = EventBus::with_limits(256, 256);
        for seq in 0..200 {
            bus.emit(sample_event(seq));
        }
        let _ = bus.drain_up_to(150);
        assert_eq!(bus.pending_count(), 50);
        assert_eq!(bus.history_count(), 150);

        bus.set_max_pending(4);
        assert_eq!(bus.pending_count(), 4);
        assert_eq!(bus.dropped_pending_count(), 46);
        let pending_ticks: Vec<u64> = bus.pending_queue().iter().map(|e| e.sim_tick).collect();
        assert_eq!(pending_ticks, vec![196, 197, 198, 199]);

        bus.set_max_history(6);
        assert_eq!(bus.history_count(), 6);
        let hist_ticks: Vec<u64> = bus.history().iter().map(|e| e.sim_tick).collect();
        assert_eq!(hist_ticks, vec![144, 145, 146, 147, 148, 149]);

        bus.clear();
        bus.shrink_to_fit();
        assert_eq!(bus.pending_count(), 0);
        assert_eq!(bus.history_count(), 0);
        assert_eq!(bus.pending_allocated_capacity(), 0);
        assert_eq!(bus.history_allocated_capacity(), 0);
    }

    #[test]
    fn high_volume_streaming_drain_maintains_exact_window_in_constant_ring_space() {
        let mut bus = EventBus::new(4_096);
        let mut next_seq = 0_u64;
        for _tick in 0..128 {
            for _ in 0..64 {
                bus.emit(sample_event(next_seq));
                next_seq += 1;
            }
            let drained = bus.drain_pending();
            assert_eq!(drained.len(), 64);
        }

        assert_eq!(bus.total_drained_count(), 8_192);
        assert_eq!(bus.history_count(), 4_096);
        assert_eq!(bus.history().front().map(|e| e.sim_tick), Some(4_096));
        assert_eq!(bus.history().back().map(|e| e.sim_tick), Some(8_191));
    }
}

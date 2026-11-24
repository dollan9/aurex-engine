#![forbid(unsafe_code)]

use crate::metrics::{FrameMetricsSummary, FrameSample};
use crate::telemetry::{SystemTelemetry, TelemetryCollector};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const MAX_FRAME_SAMPLES: usize = 1024;
pub const DEFAULT_TELEMETRY_POLL_INTERVAL_MS: u64 = 500;

/// Bounded ring-buffer profiler recording frame samples and rate-limited system telemetry.
pub struct ProfilerRecorder {
    samples: VecDeque<FrameSample>,
    max_samples: usize,
    collector: TelemetryCollector,
    cached_telemetry: SystemTelemetry,
    last_telemetry_poll: Option<Instant>,
    min_poll_interval: Duration,
    telemetry_poll_count: u64,
}

impl Default for ProfilerRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl ProfilerRecorder {
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity_and_interval(
            MAX_FRAME_SAMPLES,
            Duration::from_millis(DEFAULT_TELEMETRY_POLL_INTERVAL_MS),
        )
    }

    #[must_use]
    pub fn with_capacity_and_interval(max_samples: usize, min_poll_interval: Duration) -> Self {
        let mut collector = TelemetryCollector::new();
        let cached_telemetry = collector.poll(false);
        Self {
            samples: VecDeque::with_capacity(max_samples.max(1)),
            max_samples: max_samples.max(1),
            collector,
            cached_telemetry,
            last_telemetry_poll: None,
            min_poll_interval,
            telemetry_poll_count: 0,
        }
    }

    /// Push a new frame sample into the bounded ring buffer (evicting oldest beyond 1024).
    pub fn record_frame(&mut self, sample: FrameSample) {
        if self.samples.len() >= self.max_samples {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// Compute real statistics over currently buffered frame samples (returns zeros when empty).
    #[must_use]
    pub fn summarize(&self) -> FrameMetricsSummary {
        FrameMetricsSummary::from_samples(self.samples.iter())
    }

    /// Return the most recently cached hardware telemetry without polling OS APIs.
    #[must_use]
    pub fn latest_system_telemetry(&self) -> &SystemTelemetry {
        &self.cached_telemetry
    }

    /// Poll `sysinfo` and optional `nvidia-smi` if at least `min_poll_interval` (500ms) has elapsed.
    pub fn refresh_system_telemetry(&mut self) -> &SystemTelemetry {
        if let Some(last) = self.last_telemetry_poll
            && last.elapsed() < self.min_poll_interval
        {
            return &self.cached_telemetry;
        }
        self.cached_telemetry = self.collector.poll(true);
        self.last_telemetry_poll = Some(Instant::now());
        self.telemetry_poll_count = self.telemetry_poll_count.saturating_add(1);
        &self.cached_telemetry
    }

    #[must_use]
    pub fn samples(&self) -> &VecDeque<FrameSample> {
        &self.samples
    }

    #[must_use]
    pub fn latest_frame(&self) -> Option<&FrameSample> {
        self.samples.back()
    }

    #[must_use]
    pub fn telemetry_poll_count(&self) -> u64 {
        self.telemetry_poll_count
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }
}

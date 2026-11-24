#![forbid(unsafe_code)]

use crate::registry::PropertyValue;
use aurex_core::EntityUuid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Structured event published through the engine event bus for systems, Blueprints, and scripts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineEvent {
    pub event_name: String,
    pub source_entity: Option<EntityUuid>,
    pub target_entity: Option<EntityUuid>,
    pub payload: BTreeMap<String, PropertyValue>,
    pub sim_tick: u64,
}

/// Bounded in-memory event queue flushed per simulation/frame tick.
#[derive(Debug, Default, Clone)]
pub struct EventBus {
    pending: Vec<EngineEvent>,
    history: Vec<EngineEvent>,
    max_history: usize,
}

impl EventBus {
    #[must_use]
    pub fn new(max_history: usize) -> Self {
        Self {
            pending: Vec::new(),
            history: Vec::new(),
            max_history: max_history.max(16),
        }
    }

    pub fn emit(&mut self, event: EngineEvent) {
        self.pending.push(event);
    }

    pub fn drain_pending(&mut self) -> Vec<EngineEvent> {
        let drained = std::mem::take(&mut self.pending);
        for ev in &drained {
            if self.history.len() >= self.max_history {
                self.history.remove(0);
            }
            self.history.push(ev.clone());
        }
        drained
    }

    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    #[must_use]
    pub fn history(&self) -> &[EngineEvent] {
        &self.history
    }
}

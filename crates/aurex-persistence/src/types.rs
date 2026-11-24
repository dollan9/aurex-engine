#![forbid(unsafe_code)]

use aurex_core::{EntityUuid, StructuralPartId, WorldId};
use serde::{Deserialize, Serialize};

/// Canonical world metadata stored in the `save_meta` key-value table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldSaveMeta {
    pub save_format_version: u32,
    pub world_id: WorldId,
    pub world_seed: u64,
    pub generator_version: u32,
    pub sim_tick: u64,
    pub sim_seconds: f64,
    pub rng_state_json: String,
    pub sha256: String,
}

/// Persistent structural damage record for an individual building component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructuralDamageRecord {
    pub building_uuid: EntityUuid,
    pub part_id: StructuralPartId,
    pub health: f32,
    pub destroyed: bool,
    pub state_json: String,
}

/// Summary metadata for a stored full-world snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotInfo {
    pub snapshot_id: String,
    pub created_unix_secs: u64,
    pub sim_tick: u64,
    pub compressed_bytes: usize,
}

/// Persisted simulation event log entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventRecord {
    pub id: i64,
    pub sim_tick: u64,
    pub event_json: String,
}

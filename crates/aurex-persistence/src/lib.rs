#![forbid(unsafe_code)]

//! SQLite WAL + Zstd world persistence engine supporting delta chunk saves, entity state,
//! offscreen structural damage, snapshots, SHA-256 integrity checks, and v1->v2 migration.

pub mod database;
pub mod engine;
pub mod migrator;
pub mod types;

pub use database::SaveDatabase;
pub use engine::SaveEngine;
pub use migrator::{CURRENT_SAVE_VERSION, SaveMigrator};
pub use types::{EventRecord, SnapshotInfo, StructuralDamageRecord, WorldSaveMeta};

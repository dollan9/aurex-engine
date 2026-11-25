#![forbid(unsafe_code)]

//! Scene document serialization, hierarchical prefabs with overrides and structural parts,
//! snapshot-based Undo/Redo history, and isolated Play-In-Editor (PIE) sessions.

pub mod document;
pub mod pie;
pub mod prefab;
pub mod undo;

pub use document::{WORLD_SCHEMA_VERSION, WorldDocument, WorldLayer};
pub use pie::PieSession;
pub use prefab::{PrefabDefinition, PrefabInstanceRef, SerializedEntity, StructuralPartRecord};
pub use undo::{
    DEFAULT_UNDO_HISTORY_LIMIT, EntityDelta, UndoAction, UndoRedoStack, WorldDelta,
    WorldMetadataDelta, apply_serialized_entity_to_ecs,
};

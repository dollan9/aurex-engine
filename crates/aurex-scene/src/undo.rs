#![forbid(unsafe_code)]

//! Bounded incremental undo/redo stack with entity-level delta diffing.
//!
//! Stores compact `WorldDelta` structures (only changed, created, or deleted entities)
//! rather than cloning and rebuilding whole worlds on every edit, undo, or redo.

use crate::document::{WorldDocument, WorldLayer};
use crate::prefab::{PrefabDefinition, SerializedEntity};
use aurex_core::{EngineResult, EntityUuid};
use aurex_ecs::{AurexWorld, DynamicComponents, EntityMeta, Hierarchy, Transform3D};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

pub const DEFAULT_UNDO_HISTORY_LIMIT: usize = 100;

/// Single labeled world snapshot stored in the editor undo/redo history.
/// Preserved for backward compatibility.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UndoAction {
    pub label: String,
    pub snapshot: WorldDocument,
}

/// Atomic mutation to a single entity within an undo delta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityDelta {
    pub uuid: EntityUuid,
    /// Pre-edit state: `None` if the entity was newly spawned by this action.
    pub before: Option<SerializedEntity>,
    /// Post-edit state: `None` if the entity was despawned by this action.
    pub after: Option<SerializedEntity>,
}

/// Delta capturing scene document metadata differences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldMetadataDelta {
    pub before_name: String,
    pub after_name: String,
    pub before_seed: u64,
    pub after_seed: u64,
    pub before_layers: Vec<WorldLayer>,
    pub after_layers: Vec<WorldLayer>,
    pub before_prefabs: BTreeMap<String, PrefabDefinition>,
    pub after_prefabs: BTreeMap<String, PrefabDefinition>,
}

/// Compact entity-level differential snapshot between two world states.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldDelta {
    pub label: String,
    pub entity_deltas: Vec<EntityDelta>,
    pub metadata_delta: Option<WorldMetadataDelta>,
    pub full_snapshot: Option<WorldDocument>,
}

impl WorldDelta {
    /// Compute the minimal difference between `before` and `after` documents.
    #[must_use]
    pub fn from_diff(
        label: impl Into<String>,
        before: &WorldDocument,
        after: &WorldDocument,
    ) -> Self {
        let before_map: BTreeMap<EntityUuid, &SerializedEntity> =
            before.entities.iter().map(|e| (e.uuid, e)).collect();
        let after_map: BTreeMap<EntityUuid, &SerializedEntity> =
            after.entities.iter().map(|e| (e.uuid, e)).collect();

        let mut entity_deltas = Vec::new();

        // Detect modified or deleted entities
        for (uuid, before_ent) in &before_map {
            if let Some(after_ent) = after_map.get(uuid) {
                if *before_ent != *after_ent {
                    entity_deltas.push(EntityDelta {
                        uuid: *uuid,
                        before: Some((*before_ent).clone()),
                        after: Some((*after_ent).clone()),
                    });
                }
            } else {
                entity_deltas.push(EntityDelta {
                    uuid: *uuid,
                    before: Some((*before_ent).clone()),
                    after: None,
                });
            }
        }

        // Detect newly created entities
        for (uuid, after_ent) in &after_map {
            if !before_map.contains_key(uuid) {
                entity_deltas.push(EntityDelta {
                    uuid: *uuid,
                    before: None,
                    after: Some((*after_ent).clone()),
                });
            }
        }

        let metadata_delta = if before.world_name != after.world_name
            || before.seed != after.seed
            || before.layers != after.layers
            || before.prefabs != after.prefabs
        {
            Some(WorldMetadataDelta {
                before_name: before.world_name.clone(),
                after_name: after.world_name.clone(),
                before_seed: before.seed,
                after_seed: after.seed,
                before_layers: before.layers.clone(),
                after_layers: after.layers.clone(),
                before_prefabs: before.prefabs.clone(),
                after_prefabs: after.prefabs.clone(),
            })
        } else {
            None
        };

        Self {
            label: label.into(),
            entity_deltas,
            metadata_delta,
            full_snapshot: None,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entity_deltas.is_empty()
            && self.metadata_delta.is_none()
            && self.full_snapshot.is_none()
    }

    #[must_use]
    pub fn changed_entities_count(&self) -> usize {
        self.entity_deltas.len()
    }

    /// Apply this delta in reverse onto `doc` (undo direction).
    pub fn apply_undo(&self, doc: &mut WorldDocument) {
        if let Some(ref snap) = self.full_snapshot {
            *doc = snap.clone();
            return;
        }
        for delta in &self.entity_deltas {
            match (&delta.before, &delta.after) {
                (None, Some(_)) => {
                    // Created by action -> delete in undo
                    doc.entities.retain(|e| e.uuid != delta.uuid);
                }
                (Some(before_ent), None) | (Some(before_ent), Some(_)) => {
                    // Deleted or modified -> restore before state
                    if let Some(pos) = doc.entities.iter().position(|e| e.uuid == delta.uuid) {
                        doc.entities[pos] = before_ent.clone();
                    } else {
                        doc.entities.push(before_ent.clone());
                        doc.entities.sort_by_key(|e| e.uuid);
                    }
                }
                (None, None) => {}
            }
        }
        if let Some(meta) = &self.metadata_delta {
            doc.world_name = meta.before_name.clone();
            doc.seed = meta.before_seed;
            doc.layers = meta.before_layers.clone();
            doc.prefabs = meta.before_prefabs.clone();
        }
        doc.is_empty_template = doc.entities.is_empty();
    }

    /// Apply this delta forward onto `doc` (redo direction).
    pub fn apply_redo(&self, doc: &mut WorldDocument) {
        if let Some(ref snap) = self.full_snapshot {
            *doc = snap.clone();
            return;
        }
        for delta in &self.entity_deltas {
            match (&delta.before, &delta.after) {
                (None, Some(after_ent)) | (Some(_), Some(after_ent)) => {
                    // Created or modified -> apply after state
                    if let Some(pos) = doc.entities.iter().position(|e| e.uuid == delta.uuid) {
                        doc.entities[pos] = after_ent.clone();
                    } else {
                        doc.entities.push(after_ent.clone());
                        doc.entities.sort_by_key(|e| e.uuid);
                    }
                }
                (Some(_), None) => {
                    // Deleted by action -> re-delete in redo
                    doc.entities.retain(|e| e.uuid != delta.uuid);
                }
                (None, None) => {}
            }
        }
        if let Some(meta) = &self.metadata_delta {
            doc.world_name = meta.after_name.clone();
            doc.seed = meta.after_seed;
            doc.layers = meta.after_layers.clone();
            doc.prefabs = meta.after_prefabs.clone();
        }
        doc.is_empty_template = doc.entities.is_empty();
    }

    /// Apply this delta in reverse directly to the active ECS world.
    pub fn apply_undo_to_ecs(&self, ecs: &mut AurexWorld) -> EngineResult<()> {
        if let Some(ref snap) = self.full_snapshot {
            return snap.apply_to_aurex_world(ecs);
        }
        for delta in &self.entity_deltas {
            match (&delta.before, &delta.after) {
                (None, Some(_)) => {
                    ecs.despawn(delta.uuid);
                }
                (Some(before_ent), None) | (Some(before_ent), Some(_)) => {
                    apply_serialized_entity_to_ecs(ecs, before_ent)?;
                }
                (None, None) => {}
            }
        }
        Ok(())
    }

    /// Apply this delta forward directly to the active ECS world.
    pub fn apply_redo_to_ecs(&self, ecs: &mut AurexWorld) -> EngineResult<()> {
        if let Some(ref snap) = self.full_snapshot {
            return snap.apply_to_aurex_world(ecs);
        }
        for delta in &self.entity_deltas {
            match (&delta.before, &delta.after) {
                (None, Some(after_ent)) | (Some(_), Some(after_ent)) => {
                    apply_serialized_entity_to_ecs(ecs, after_ent)?;
                }
                (Some(_), None) => {
                    ecs.despawn(delta.uuid);
                }
                (None, None) => {}
            }
        }
        Ok(())
    }
}

/// Helper mutating or spawning a single `SerializedEntity` in an active ECS world.
pub fn apply_serialized_entity_to_ecs(
    world: &mut AurexWorld,
    ent: &SerializedEntity,
) -> EngineResult<()> {
    if let Some(existing_entity) = world.identities.get_entity(ent.uuid) {
        if let Some(mut tf) = world.world.get_mut::<Transform3D>(existing_entity) {
            *tf = ent.transform;
        }
        if let Some(mut meta) = world.world.get_mut::<EntityMeta>(existing_entity) {
            meta.name = ent.name.clone();
            meta.enabled = ent.enabled;
            meta.tags = ent.tags.clone();
            meta.layer = if ent.layer.trim().is_empty() {
                "Default".to_string()
            } else {
                ent.layer.clone()
            };
            meta.prefab_id = ent.prefab_instance.as_ref().map(|p| p.prefab_id.clone());
        }
        if let Some(mut hier) = world.world.get_mut::<Hierarchy>(existing_entity) {
            hier.parent = ent.parent;
            hier.children = ent.children.clone();
        }
        if let Some(mut dyn_comps) = world.world.get_mut::<DynamicComponents>(existing_entity) {
            dyn_comps.components = ent.components.clone();
        }
    } else {
        let entity = world.spawn_with_uuid(ent.uuid, &ent.name, ent.transform)?;
        if let Some(mut meta) = world.world.get_mut::<EntityMeta>(entity) {
            meta.enabled = ent.enabled;
            meta.tags = ent.tags.clone();
            meta.layer = if ent.layer.trim().is_empty() {
                "Default".to_string()
            } else {
                ent.layer.clone()
            };
            meta.prefab_id = ent.prefab_instance.as_ref().map(|p| p.prefab_id.clone());
        }
        if let Some(mut hier) = world.world.get_mut::<Hierarchy>(entity) {
            hier.parent = ent.parent;
            hier.children = ent.children.clone();
        }
        if let Some(mut dyn_comps) = world.world.get_mut::<DynamicComponents>(entity) {
            dyn_comps.components = ent.components.clone();
        }
    }
    Ok(())
}

/// Bounded undo/redo stack recording compact delta snapshots.
#[derive(Debug, Clone)]
pub struct UndoRedoStack {
    undo_stack: VecDeque<WorldDelta>,
    redo_stack: VecDeque<WorldDelta>,
    max_history: usize,
}

impl Default for UndoRedoStack {
    fn default() -> Self {
        Self::new()
    }
}

impl UndoRedoStack {
    #[must_use]
    pub fn new() -> Self {
        Self::with_max_history(DEFAULT_UNDO_HISTORY_LIMIT)
    }

    #[must_use]
    pub fn with_max_history(max_history: usize) -> Self {
        Self {
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            max_history: max_history.max(1),
        }
    }

    pub fn set_max_history(&mut self, max: usize) {
        self.max_history = max.max(1);
        while self.undo_stack.len() > self.max_history {
            self.undo_stack.pop_front();
        }
        while self.redo_stack.len() > self.max_history {
            self.redo_stack.pop_front();
        }
    }

    /// Record an entity-level difference between `before` and `after` documents.
    /// Returns `true` if a non-empty delta was recorded.
    pub fn record_diff(
        &mut self,
        label: impl Into<String>,
        before: &WorldDocument,
        after: &WorldDocument,
    ) -> bool {
        let delta = WorldDelta::from_diff(label, before, after);
        if delta.is_empty() {
            return false;
        }
        self.push_delta(delta);
        true
    }

    /// Push a prepared `WorldDelta` onto the undo stack, evicting oldest if capacity reached.
    pub fn push_delta(&mut self, delta: WorldDelta) {
        self.redo_stack.clear();
        if self.undo_stack.len() >= self.max_history {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(delta);
    }

    /// Backward-compatible snapshot pusher: records a full snapshot.
    pub fn push_snapshot(&mut self, label: impl Into<String>, snapshot: WorldDocument) {
        let delta = WorldDelta {
            label: label.into(),
            entity_deltas: Vec::new(),
            metadata_delta: None,
            full_snapshot: Some(snapshot),
        };
        self.push_delta(delta);
    }

    /// Revert to previous state, returning the action label and modified `WorldDocument`.
    pub fn undo(&mut self, current: &WorldDocument) -> Option<(String, WorldDocument)> {
        let delta = self.undo_stack.pop_back()?;
        let label = delta.label.clone();
        let restored = if let Some(snap) = delta.full_snapshot {
            let redo_delta = WorldDelta {
                label: label.clone(),
                entity_deltas: Vec::new(),
                metadata_delta: None,
                full_snapshot: Some(current.clone()),
            };
            if self.redo_stack.len() >= self.max_history {
                self.redo_stack.pop_front();
            }
            self.redo_stack.push_back(redo_delta);
            snap
        } else {
            let mut doc = current.clone();
            delta.apply_undo(&mut doc);
            if self.redo_stack.len() >= self.max_history {
                self.redo_stack.pop_front();
            }
            self.redo_stack.push_back(delta);
            doc
        };
        Some((label, restored))
    }

    /// Re-apply undone state, returning the action label and modified `WorldDocument`.
    pub fn redo(&mut self, current: &WorldDocument) -> Option<(String, WorldDocument)> {
        let delta = self.redo_stack.pop_back()?;
        let label = delta.label.clone();
        let redone = if let Some(snap) = delta.full_snapshot {
            let undo_delta = WorldDelta {
                label: label.clone(),
                entity_deltas: Vec::new(),
                metadata_delta: None,
                full_snapshot: Some(current.clone()),
            };
            if self.undo_stack.len() >= self.max_history {
                self.undo_stack.pop_front();
            }
            self.undo_stack.push_back(undo_delta);
            snap
        } else {
            let mut doc = current.clone();
            delta.apply_redo(&mut doc);
            if self.undo_stack.len() >= self.max_history {
                self.undo_stack.pop_front();
            }
            self.undo_stack.push_back(delta);
            doc
        };
        Some((label, redone))
    }

    /// Apply undo in place to both `WorldDocument` and `AurexWorld` without full world rebuild.
    pub fn undo_in_place(
        &mut self,
        doc: &mut WorldDocument,
        ecs: &mut AurexWorld,
    ) -> EngineResult<Option<String>> {
        let delta = match self.undo_stack.pop_back() {
            Some(d) => d,
            None => return Ok(None),
        };
        let label = delta.label.clone();
        if let Some(ref snap) = delta.full_snapshot {
            let redo_delta = WorldDelta {
                label: label.clone(),
                entity_deltas: Vec::new(),
                metadata_delta: None,
                full_snapshot: Some(doc.clone()),
            };
            *doc = snap.clone();
            doc.apply_to_aurex_world(ecs)?;
            if self.redo_stack.len() >= self.max_history {
                self.redo_stack.pop_front();
            }
            self.redo_stack.push_back(redo_delta);
        } else {
            delta.apply_undo(doc);
            delta.apply_undo_to_ecs(ecs)?;
            if self.redo_stack.len() >= self.max_history {
                self.redo_stack.pop_front();
            }
            self.redo_stack.push_back(delta);
        }
        Ok(Some(label))
    }

    /// Apply redo in place to both `WorldDocument` and `AurexWorld` without full world rebuild.
    pub fn redo_in_place(
        &mut self,
        doc: &mut WorldDocument,
        ecs: &mut AurexWorld,
    ) -> EngineResult<Option<String>> {
        let delta = match self.redo_stack.pop_back() {
            Some(d) => d,
            None => return Ok(None),
        };
        let label = delta.label.clone();
        if let Some(ref snap) = delta.full_snapshot {
            let undo_delta = WorldDelta {
                label: label.clone(),
                entity_deltas: Vec::new(),
                metadata_delta: None,
                full_snapshot: Some(doc.clone()),
            };
            *doc = snap.clone();
            doc.apply_to_aurex_world(ecs)?;
            if self.undo_stack.len() >= self.max_history {
                self.undo_stack.pop_front();
            }
            self.undo_stack.push_back(undo_delta);
        } else {
            delta.apply_redo(doc);
            delta.apply_redo_to_ecs(ecs)?;
            if self.undo_stack.len() >= self.max_history {
                self.undo_stack.pop_front();
            }
            self.undo_stack.push_back(delta);
        }
        Ok(Some(label))
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    #[must_use]
    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    #[must_use]
    pub fn max_history(&self) -> usize {
        self.max_history
    }

    #[must_use]
    pub fn peek_undo(&self) -> Option<&WorldDelta> {
        self.undo_stack.back()
    }

    #[must_use]
    pub fn peek_redo(&self) -> Option<&WorldDelta> {
        self.redo_stack.back()
    }

    /// Total count of individual entity deltas retained across both undo and redo stacks.
    #[must_use]
    pub fn total_stored_entity_deltas(&self) -> usize {
        self.undo_stack
            .iter()
            .map(|d| d.entity_deltas.len())
            .sum::<usize>()
            + self
                .redo_stack
                .iter()
                .map(|d| d.entity_deltas.len())
                .sum::<usize>()
    }
}

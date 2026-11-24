#![forbid(unsafe_code)]

use crate::prefab::{
    PrefabDefinition, PrefabInstanceRef, SerializedEntity, instantiate_prefab_recursive,
};
use aurex_core::{ChunkCoord, EngineError, EngineResult, EntityUuid, WorldId};
use aurex_ecs::{AurexWorld, DynamicComponents, EntityMeta, Hierarchy, Transform3D};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::Path;

pub const WORLD_SCHEMA_VERSION: u32 = 1;

/// Logical visibility, editing lock, and streaming group within a world.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldLayer {
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub streaming_enabled: bool,
}

impl WorldLayer {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            visible: true,
            locked: false,
            streaming_enabled: true,
        }
    }
}

impl Default for WorldLayer {
    fn default() -> Self {
        Self::new("Default")
    }
}

/// Persistent serialized representation of a complete world or level scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldDocument {
    pub schema_version: u32,
    #[serde(default)]
    pub world_id: WorldId,
    pub world_name: String,
    #[serde(default)]
    pub seed: u64,
    #[serde(default = "default_generator_version")]
    pub generator_version: u32,
    #[serde(default)]
    pub is_empty_template: bool,
    #[serde(default = "default_layers")]
    pub layers: Vec<WorldLayer>,
    #[serde(default)]
    pub entities: Vec<SerializedEntity>,
    #[serde(default)]
    pub prefabs: BTreeMap<String, PrefabDefinition>,
}

fn default_generator_version() -> u32 {
    1
}

fn default_layers() -> Vec<WorldLayer> {
    vec![WorldLayer::default()]
}

impl WorldDocument {
    /// Construct a clean empty world template with zero entities.
    #[must_use]
    pub fn new_empty(name: impl Into<String>) -> Self {
        Self {
            schema_version: WORLD_SCHEMA_VERSION,
            world_id: WorldId::new(),
            world_name: name.into(),
            seed: 0,
            generator_version: 1,
            is_empty_template: true,
            layers: default_layers(),
            entities: Vec::new(),
            prefabs: BTreeMap::new(),
        }
    }

    /// Snapshot an active `AurexWorld` ECS instance into a serializable `WorldDocument`.
    #[must_use]
    pub fn from_aurex_world(world: &AurexWorld, name: impl Into<String>, seed: u64) -> Self {
        let mut entities = Vec::new();
        let mut seen_layers = BTreeSet::new();
        seen_layers.insert("Default".to_string());

        for entity_ref in world.world.iter_entities() {
            let Some(meta) = entity_ref.get::<EntityMeta>() else {
                continue;
            };
            let transform = entity_ref.get::<Transform3D>().copied().unwrap_or_default();
            let hierarchy = entity_ref.get::<Hierarchy>().cloned().unwrap_or_default();
            let components = entity_ref
                .get::<DynamicComponents>()
                .map(|dc| dc.components.clone())
                .unwrap_or_default();

            let layer_name = if meta.layer.trim().is_empty() {
                "Default".to_string()
            } else {
                meta.layer.clone()
            };
            seen_layers.insert(layer_name.clone());

            let prefab_instance = meta.prefab_id.as_ref().map(PrefabInstanceRef::new);

            entities.push(SerializedEntity {
                uuid: meta.uuid,
                name: meta.name.clone(),
                enabled: meta.enabled,
                tags: meta.tags.clone(),
                layer: layer_name,
                parent: hierarchy.parent,
                children: hierarchy.children,
                transform,
                components,
                prefab_instance,
                structural_parts: Vec::new(),
            });
        }

        entities.sort_by_key(|e| e.uuid);

        let mut layers = vec![WorldLayer::default()];
        for layer_name in seen_layers {
            if layer_name != "Default" {
                layers.push(WorldLayer::new(layer_name));
            }
        }

        Self {
            schema_version: WORLD_SCHEMA_VERSION,
            world_id: WorldId::new(),
            world_name: name.into(),
            seed,
            generator_version: 1,
            is_empty_template: entities.is_empty(),
            layers,
            entities,
            prefabs: BTreeMap::new(),
        }
    }

    /// Replace the contents of `world` with all entities described by this `WorldDocument`.
    pub fn apply_to_aurex_world(&self, world: &mut AurexWorld) -> EngineResult<()> {
        let existing_uuids: Vec<EntityUuid> = world
            .world
            .iter_entities()
            .filter_map(|e| e.get::<EntityMeta>().map(|m| m.uuid))
            .collect();
        for uuid in existing_uuids {
            world.despawn(uuid);
        }

        for ent in &self.entities {
            let entity = world.spawn_with_uuid(ent.uuid, &ent.name, ent.transform)?;

            if let Some(mut meta) = world.world.get_mut::<EntityMeta>(entity) {
                meta.enabled = ent.enabled;
                meta.tags = ent.tags.clone();
                meta.layer = if ent.layer.trim().is_empty() {
                    "Default".to_string()
                } else {
                    ent.layer.clone()
                };
                meta.prefab_id = ent
                    .prefab_instance
                    .as_ref()
                    .map(|prefab_ref| prefab_ref.prefab_id.clone());
            }

            if let Some(mut hierarchy) = world.world.get_mut::<Hierarchy>(entity) {
                hierarchy.parent = ent.parent;
                hierarchy.children = ent.children.clone();
            }

            if let Some(mut dyn_comps) = world.world.get_mut::<DynamicComponents>(entity) {
                dyn_comps.components = ent.components.clone();
            }
        }

        Ok(())
    }

    /// Persist this `WorldDocument` to disk as formatted JSON.
    pub fn save_to_file(&self, path: &Path) -> EngineResult<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }

    /// Load and validate a `WorldDocument` from a JSON file on disk.
    pub fn load_from_file(path: &Path) -> EngineResult<Self> {
        let text = fs::read_to_string(path)?;
        let doc: Self = serde_json::from_str(&text)?;
        if doc.schema_version == 0 || doc.schema_version > WORLD_SCHEMA_VERSION {
            return Err(EngineError::validation(format!(
                "Unsupported world schema version {} (supported: 1..={WORLD_SCHEMA_VERSION})",
                doc.schema_version
            )));
        }
        Ok(doc)
    }

    /// Instantiate a registered prefab at `position`, expanding any nested prefabs and
    /// assigning unique per-instance `EntityUuid` and `StructuralPartId` values.
    pub fn instantiate_prefab(
        &mut self,
        prefab_id: &str,
        position: [f32; 3],
    ) -> EngineResult<Vec<EntityUuid>> {
        let instance_ref = PrefabInstanceRef::new(prefab_id);
        self.instantiate_prefab_instance(&instance_ref, position)
    }

    /// Instantiate a prefab using an explicit `PrefabInstanceRef` (preserving variant and overrides).
    pub fn instantiate_prefab_instance(
        &mut self,
        instance_ref: &PrefabInstanceRef,
        position: [f32; 3],
    ) -> EngineResult<Vec<EntityUuid>> {
        let mut active_stack = HashSet::new();
        let (spawned_entities, spawned_uuids) = instantiate_prefab_recursive(
            &self.prefabs,
            instance_ref,
            position,
            0,
            &mut active_stack,
        )?;
        self.entities.extend(spawned_entities);
        self.is_empty_template = false;
        Ok(spawned_uuids)
    }

    /// Return all serialized entities whose X/Z position falls within `coord` for `chunk_size`.
    #[must_use]
    pub fn entities_in_chunk(&self, coord: ChunkCoord, chunk_size: f32) -> Vec<&SerializedEntity> {
        self.entities
            .iter()
            .filter(|ent| {
                let entity_chunk = ChunkCoord::from_world_pos(
                    ent.transform.position[0],
                    ent.transform.position[2],
                    chunk_size,
                );
                entity_chunk.x == coord.x && entity_chunk.z == coord.z
            })
            .collect()
    }
}

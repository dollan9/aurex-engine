#![forbid(unsafe_code)]

use aurex_core::{EngineError, EngineResult, EntityUuid, StructuralPartId};
use aurex_ecs::{ComponentInstance, PropertyValue, Transform3D};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Persistent record for an individual structural element inside a building or nested prefab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructuralPartRecord {
    pub part_id: StructuralPartId,
    pub label: String,
    pub kind: String,
    pub health: f32,
    pub max_health: f32,
    pub destroyed: bool,
    pub open_state: f32,
}

impl StructuralPartRecord {
    #[must_use]
    pub fn new(
        part_id: StructuralPartId,
        label: impl Into<String>,
        kind: impl Into<String>,
        max_health: f32,
    ) -> Self {
        Self {
            part_id,
            label: label.into(),
            kind: kind.into(),
            health: max_health,
            max_health,
            destroyed: false,
            open_state: 0.0,
        }
    }
}

/// Reference to an instantiated prefab with optional variant and property overrides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrefabInstanceRef {
    pub prefab_id: String,
    pub variant: Option<String>,
    /// Outer key targets either a component type ID (e.g. `"aurex.mesh_renderer"`) or
    /// `"EntityName::component_type_id"`; inner key is the field name.
    pub overrides: BTreeMap<String, BTreeMap<String, PropertyValue>>,
}

impl PrefabInstanceRef {
    #[must_use]
    pub fn new(prefab_id: impl Into<String>) -> Self {
        Self {
            prefab_id: prefab_id.into(),
            variant: None,
            overrides: BTreeMap::new(),
        }
    }
}

/// Reusable hierarchical prefab template supporting nested prefabs and structural parts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrefabDefinition {
    pub id: String,
    pub name: String,
    pub root_entities: Vec<SerializedEntity>,
    pub nested_prefabs: Vec<PrefabInstanceRef>,
    pub destructible: bool,
    pub tags: Vec<String>,
}

/// Complete serializable representation of a scene entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SerializedEntity {
    pub uuid: EntityUuid,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_layer_name")]
    pub layer: String,
    #[serde(default)]
    pub parent: Option<EntityUuid>,
    #[serde(default)]
    pub children: Vec<EntityUuid>,
    #[serde(default)]
    pub transform: Transform3D,
    #[serde(default)]
    pub components: BTreeMap<String, ComponentInstance>,
    #[serde(default)]
    pub prefab_instance: Option<PrefabInstanceRef>,
    #[serde(default)]
    pub structural_parts: Vec<StructuralPartRecord>,
}

impl SerializedEntity {
    #[must_use]
    pub fn new(uuid: EntityUuid, name: impl Into<String>, transform: Transform3D) -> Self {
        Self {
            uuid,
            name: name.into(),
            enabled: true,
            tags: Vec::new(),
            layer: default_layer_name(),
            parent: None,
            children: Vec::new(),
            transform,
            components: BTreeMap::new(),
            prefab_instance: None,
            structural_parts: Vec::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_layer_name() -> String {
    "Default".to_string()
}

const MAX_PREFAB_DEPTH: usize = 32;

/// Recursively instantiate a prefab (and any nested prefabs) into flat `SerializedEntity` records.
pub(crate) fn instantiate_prefab_recursive(
    prefabs: &BTreeMap<String, PrefabDefinition>,
    instance_ref: &PrefabInstanceRef,
    position: [f32; 3],
    depth: usize,
    active_stack: &mut HashSet<String>,
) -> EngineResult<(Vec<SerializedEntity>, Vec<EntityUuid>)> {
    if depth > MAX_PREFAB_DEPTH {
        return Err(EngineError::validation(format!(
            "Prefab instantiation exceeded max nesting depth ({MAX_PREFAB_DEPTH})"
        )));
    }
    if !active_stack.insert(instance_ref.prefab_id.clone()) {
        return Err(EngineError::validation(format!(
            "Cyclic prefab reference detected for '{}'",
            instance_ref.prefab_id
        )));
    }

    let result = (|| {
        let def = prefabs.get(&instance_ref.prefab_id).ok_or_else(|| {
            EngineError::not_found(format!("Prefab '{}' not found", instance_ref.prefab_id))
        })?;

        let mut uuid_remap: HashMap<EntityUuid, EntityUuid> =
            HashMap::with_capacity(def.root_entities.len());
        for template in &def.root_entities {
            uuid_remap.insert(template.uuid, EntityUuid::new());
        }

        let mut instantiated: Vec<SerializedEntity> = Vec::with_capacity(def.root_entities.len());
        let mut spawned_uuids: Vec<EntityUuid> = Vec::with_capacity(def.root_entities.len());
        let mut primary_root_idx: Option<usize> = None;

        for (idx, template) in def.root_entities.iter().enumerate() {
            let new_uuid = uuid_remap.get(&template.uuid).copied().ok_or_else(|| {
                EngineError::new(aurex_core::ErrorCode::InternalError, "Missing UUID remap")
            })?;

            let mapped_parent = template
                .parent
                .and_then(|old_parent| uuid_remap.get(&old_parent).copied());
            let mapped_children = template
                .children
                .iter()
                .filter_map(|old_child| uuid_remap.get(old_child).copied())
                .collect();

            let mut entity = template.clone();
            entity.uuid = new_uuid;
            entity.parent = mapped_parent;
            entity.children = mapped_children;

            if mapped_parent.is_none() {
                if primary_root_idx.is_none() {
                    primary_root_idx = Some(idx);
                }
                entity.transform.position[0] += position[0];
                entity.transform.position[1] += position[1];
                entity.transform.position[2] += position[2];
            }

            // Assign deterministic per-instance StructuralPartIds tied to the new entity UUID.
            for (part_idx, part) in entity.structural_parts.iter_mut().enumerate() {
                let slot = u32::try_from(part_idx).unwrap_or(u32::MAX);
                part.part_id =
                    StructuralPartId::from_building_and_slot(new_uuid, slot, &part.label);
            }

            if entity.prefab_instance.is_none() {
                entity.prefab_instance = Some(instance_ref.clone());
            }

            apply_overrides(&mut entity, &instance_ref.overrides);

            spawned_uuids.push(new_uuid);
            instantiated.push(entity);
        }

        // Instantiate nested prefabs declared on this prefab definition.
        for nested_ref in &def.nested_prefabs {
            let (mut nested_entities, nested_uuids) = instantiate_prefab_recursive(
                prefabs,
                nested_ref,
                position,
                depth + 1,
                active_stack,
            )?;

            if let Some(root_idx) = primary_root_idx {
                let outer_root_uuid = instantiated[root_idx].uuid;
                for nested_ent in &mut nested_entities {
                    if nested_ent.parent.is_none() {
                        nested_ent.parent = Some(outer_root_uuid);
                        instantiated[root_idx].children.push(nested_ent.uuid);
                    }
                    // Allow the outer PrefabInstanceRef to override nested prefab entities as well.
                    apply_overrides(nested_ent, &instance_ref.overrides);
                }
            } else {
                for nested_ent in &mut nested_entities {
                    apply_overrides(nested_ent, &instance_ref.overrides);
                }
            }

            spawned_uuids.extend(nested_uuids);
            instantiated.extend(nested_entities);
        }

        Ok((instantiated, spawned_uuids))
    })();

    active_stack.remove(&instance_ref.prefab_id);
    result
}

fn apply_overrides(
    entity: &mut SerializedEntity,
    overrides: &BTreeMap<String, BTreeMap<String, PropertyValue>>,
) {
    for (target_key, field_map) in overrides {
        if let Some((entity_filter, comp_id)) = target_key.split_once("::") {
            if entity.name == entity_filter || entity.uuid.to_string() == entity_filter {
                apply_component_fields(entity, comp_id, field_map);
            }
        } else if entity.components.contains_key(target_key) {
            apply_component_fields(entity, target_key, field_map);
        } else if entity.name == *target_key {
            apply_entity_property_map(entity, field_map);
        }
    }
}

fn apply_component_fields(
    entity: &mut SerializedEntity,
    comp_id: &str,
    field_map: &BTreeMap<String, PropertyValue>,
) {
    if let Some(comp) = entity.components.get_mut(comp_id) {
        for (field_name, value) in field_map {
            comp.fields.insert(field_name.clone(), value.clone());
        }
    }
}

fn apply_entity_property_map(
    entity: &mut SerializedEntity,
    field_map: &BTreeMap<String, PropertyValue>,
) {
    for (key, value) in field_map {
        if let Some((comp_id, field_name)) = key.rsplit_once('.') {
            if let Some(comp) = entity.components.get_mut(comp_id) {
                comp.fields.insert(field_name.to_string(), value.clone());
            }
        } else {
            match (key.as_str(), value) {
                ("enabled", PropertyValue::Bool(v)) => entity.enabled = *v,
                ("layer", PropertyValue::String(v)) => entity.layer = v.clone(),
                ("position", PropertyValue::Vec3(v)) => entity.transform.position = *v,
                ("rotation_deg", PropertyValue::Vec3(v)) => entity.transform.rotation_deg = *v,
                ("scale", PropertyValue::Vec3(v)) => entity.transform.scale = *v,
                _ => {}
            }
        }
    }
}

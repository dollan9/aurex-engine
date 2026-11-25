#![forbid(unsafe_code)]

use crate::components::{EntityMeta, Hierarchy, Transform3D};
use crate::events::EventBus;
use crate::registry::{ComponentRegistry, DynamicComponents, PropertyValue};
use aurex_core::{EngineError, EngineResult, EntityUuid};
use bevy_ecs::prelude::{Entity, World};
use std::collections::HashMap;

/// Bidirectional O(1) index mapping persistent EntityUuids to ephemeral Bevy ECS Entity handles.
#[derive(Debug, Default)]
pub struct EntityIdentityMap {
    uuid_to_entity: HashMap<EntityUuid, Entity>,
    entity_to_uuid: HashMap<Entity, EntityUuid>,
}

impl EntityIdentityMap {
    pub fn insert(&mut self, uuid: EntityUuid, entity: Entity) {
        if let Some(previous_entity) = self.uuid_to_entity.remove(&uuid) {
            self.entity_to_uuid.remove(&previous_entity);
        }
        if let Some(previous_uuid) = self.entity_to_uuid.remove(&entity) {
            self.uuid_to_entity.remove(&previous_uuid);
        }
        self.uuid_to_entity.insert(uuid, entity);
        self.entity_to_uuid.insert(entity, uuid);
    }

    pub fn remove_by_uuid(&mut self, uuid: EntityUuid) -> Option<Entity> {
        if let Some(entity) = self.uuid_to_entity.remove(&uuid) {
            self.entity_to_uuid.remove(&entity);
            Some(entity)
        } else {
            None
        }
    }

    #[must_use]
    pub fn get_entity(&self, uuid: EntityUuid) -> Option<Entity> {
        self.uuid_to_entity.get(&uuid).copied()
    }

    #[must_use]
    pub fn get_uuid(&self, entity: Entity) -> Option<EntityUuid> {
        self.entity_to_uuid.get(&entity).copied()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.uuid_to_entity.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.uuid_to_entity.is_empty()
    }
}

/// Primary runtime ECS container backed by `bevy_ecs::world::World`.
pub struct AurexWorld {
    pub world: World,
    pub identities: EntityIdentityMap,
    pub registry: ComponentRegistry,
    pub events: EventBus,
}

impl Default for AurexWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl AurexWorld {
    #[must_use]
    pub fn new() -> Self {
        Self {
            world: World::new(),
            identities: EntityIdentityMap::default(),
            registry: ComponentRegistry::with_builtin_components(),
            events: EventBus::new(4096),
        }
    }

    /// Spawn an entity with an explicit persistent UUID (e.g. from disk save or Living World promotion).
    pub fn spawn_with_uuid(
        &mut self,
        uuid: EntityUuid,
        name: impl Into<String>,
        transform: Transform3D,
    ) -> EngineResult<Entity> {
        if self.identities.get_entity(uuid).is_some() {
            return Err(EngineError::already_exists(format!(
                "Entity with persistent UUID {uuid} already active in world"
            )));
        }
        let entity = self
            .world
            .spawn((
                EntityMeta::new(uuid, name),
                transform,
                Hierarchy::default(),
                DynamicComponents::default(),
            ))
            .id();
        self.identities.insert(uuid, entity);
        Ok(entity)
    }

    /// Spawn a brand-new entity with a fresh UUIDv7 persistent identity.
    pub fn spawn_named(&mut self, name: impl Into<String>, transform: Transform3D) -> EntityUuid {
        let uuid = EntityUuid::new();
        let entity = self
            .world
            .spawn((
                EntityMeta::new(uuid, name),
                transform,
                Hierarchy::default(),
                DynamicComponents::default(),
            ))
            .id();
        self.identities.insert(uuid, entity);
        uuid
    }

    pub fn despawn(&mut self, uuid: EntityUuid) -> bool {
        if let Some(entity) = self.identities.remove_by_uuid(uuid) {
            self.world.despawn(entity);
            true
        } else {
            false
        }
    }

    pub fn add_component(&mut self, uuid: EntityUuid, type_id: &str) -> EngineResult<()> {
        let instance = self.registry.instantiate(type_id)?;
        let entity = self
            .identities
            .get_entity(uuid)
            .ok_or_else(|| EngineError::not_found(format!("Entity {uuid} not found")))?;
        let mut dyn_comps = self
            .world
            .get_mut::<DynamicComponents>(entity)
            .ok_or_else(|| EngineError::not_found("DynamicComponents missing on entity"))?;
        dyn_comps.insert(instance);
        Ok(())
    }

    /// Detaches a registered component from `uuid`, returning whether it was present.
    pub fn remove_component(&mut self, uuid: EntityUuid, type_id: &str) -> EngineResult<bool> {
        let entity = self
            .identities
            .get_entity(uuid)
            .ok_or_else(|| EngineError::not_found(format!("Entity {uuid} not found")))?;
        let mut dyn_comps = self
            .world
            .get_mut::<DynamicComponents>(entity)
            .ok_or_else(|| EngineError::not_found("DynamicComponents missing on entity"))?;
        Ok(dyn_comps.remove(type_id).is_some())
    }

    /// Assigns `parent_uuid` (`None` detaches to root) and maintains bidirectional Hierarchy links while blocking cycles.
    pub fn set_parent(
        &mut self,
        child_uuid: EntityUuid,
        parent_uuid: Option<EntityUuid>,
    ) -> EngineResult<()> {
        if parent_uuid == Some(child_uuid) {
            return Err(EngineError::validation("Entity cannot parent itself"));
        }
        let child_ent = self.identities.get_entity(child_uuid).ok_or_else(|| {
            EngineError::not_found(format!("Child entity {child_uuid} not found"))
        })?;
        if let Some(p_uuid) = parent_uuid {
            if self.identities.get_entity(p_uuid).is_none() {
                return Err(EngineError::not_found(format!(
                    "Parent entity {p_uuid} not found"
                )));
            }
            let mut cursor = Some(p_uuid);
            let mut steps = 0usize;
            while let Some(curr) = cursor {
                if curr == child_uuid {
                    return Err(EngineError::validation("Hierarchy cycle detected"));
                }
                if steps > 1024 {
                    break;
                }
                steps += 1;
                cursor = self
                    .identities
                    .get_entity(curr)
                    .and_then(|e| self.world.get::<Hierarchy>(e))
                    .and_then(|h| h.parent);
            }
        }

        let old_parent = self
            .world
            .get::<Hierarchy>(child_ent)
            .and_then(|h| h.parent);
        if let Some(old_p) = old_parent
            && let Some(old_p_ent) = self.identities.get_entity(old_p)
            && let Some(mut h) = self.world.get_mut::<Hierarchy>(old_p_ent)
        {
            h.children.retain(|id| *id != child_uuid);
        }
        if let Some(mut child_h) = self.world.get_mut::<Hierarchy>(child_ent) {
            child_h.parent = parent_uuid;
        }
        if let Some(new_p) = parent_uuid
            && let Some(new_p_ent) = self.identities.get_entity(new_p)
            && let Some(mut new_h) = self.world.get_mut::<Hierarchy>(new_p_ent)
            && !new_h.children.contains(&child_uuid)
        {
            new_h.children.push(child_uuid);
        }
        Ok(())
    }

    pub fn set_property(
        &mut self,
        uuid: EntityUuid,
        type_id: &str,
        field: &str,
        value: PropertyValue,
    ) -> EngineResult<()> {
        self.registry.validate_field(type_id, field, &value)?;
        let entity = self
            .identities
            .get_entity(uuid)
            .ok_or_else(|| EngineError::not_found(format!("Entity {uuid} not found")))?;
        let mut dyn_comps = self
            .world
            .get_mut::<DynamicComponents>(entity)
            .ok_or_else(|| EngineError::not_found("DynamicComponents missing on entity"))?;
        let comp = dyn_comps.get_mut(type_id).ok_or_else(|| {
            EngineError::not_found(format!("Component {type_id} not attached to {uuid}"))
        })?;
        comp.fields.insert(field.to_string(), value);
        Ok(())
    }

    #[must_use]
    pub fn entity_count(&self) -> usize {
        self.identities.len()
    }
}

#[cfg(test)]
mod identity_map_tests {
    use super::EntityIdentityMap;
    use aurex_core::EntityUuid;
    use bevy_ecs::world::World;

    #[test]
    fn replacing_uuid_removes_the_old_reverse_mapping() {
        let mut world = World::new();
        let old_entity = world.spawn_empty().id();
        let new_entity = world.spawn_empty().id();
        let uuid = EntityUuid::new();
        let mut identities = EntityIdentityMap::default();

        identities.insert(uuid, old_entity);
        identities.insert(uuid, new_entity);

        assert_eq!(identities.get_entity(uuid), Some(new_entity));
        assert_eq!(identities.get_uuid(old_entity), None);
        assert_eq!(identities.get_uuid(new_entity), Some(uuid));
        assert_eq!(identities.len(), 1);
    }

    #[test]
    fn reassigning_entity_removes_the_old_uuid_mapping() {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let old_uuid = EntityUuid::new();
        let new_uuid = EntityUuid::new();
        let mut identities = EntityIdentityMap::default();

        identities.insert(old_uuid, entity);
        identities.insert(new_uuid, entity);

        assert_eq!(identities.get_entity(old_uuid), None);
        assert_eq!(identities.get_entity(new_uuid), Some(entity));
        assert_eq!(identities.get_uuid(entity), Some(new_uuid));
        assert_eq!(identities.len(), 1);
    }
}

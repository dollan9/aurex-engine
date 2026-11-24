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

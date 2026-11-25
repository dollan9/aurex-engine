#![forbid(unsafe_code)]

//! Bevy ECS wrapper, persistent EntityUuid <-> Entity mapping, Component Registry with
//! runtime property reflection, scene hierarchy, and typed/named EventBus.

pub mod components;
pub mod events;
pub mod registry;
pub mod world;

pub use components::{EntityMeta, Hierarchy, Transform3D};
pub use events::{
    DEFAULT_MAX_EVENT_HISTORY, DEFAULT_MAX_PENDING_EVENTS, EngineEvent, EventBus,
    EventOverflowPolicy, EventQueueFullError,
};
pub use registry::{
    ComponentDescriptor, ComponentInstance, ComponentRegistry, DynamicComponents, FieldDescriptor,
    PropertyKind, PropertyValue,
};
pub use world::{AurexWorld, EntityIdentityMap};

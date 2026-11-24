#![forbid(unsafe_code)]

//! Public Rust SDK for building game scripts, custom components, custom systems,
//! custom Blueprint/Brain nodes, and native plugins on top of Aurex Engine.

use aurex_core::{EngineResult, EntityUuid};
use aurex_ecs::{AurexWorld, ComponentDescriptor, ComponentRegistry, PropertyValue};
use std::collections::BTreeMap;

pub mod prelude {
    pub use crate::{
        BlueprintNodeContext, BlueprintNodeSpec, CustomComponent, CustomSystem, EnginePlugin,
        PluginManifest, ScriptWorldView,
    };
    pub use aurex_core::{
        AssetId, CommandId, ComponentTypeId, DeterministicRng, EngineError, EngineResult,
        EntityUuid,
    };
    pub use aurex_ecs::{
        ComponentDescriptor, ComponentInstance, ComponentRegistry, FieldDescriptor, PropertyKind,
        PropertyValue, Transform3D,
    };
    pub use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
}

/// Trait implemented by user-authored Rust components to expose typed properties
/// to the Inspector, Blueprints, CLI, MCP, and persistence layers.
pub trait CustomComponent: Send + Sync + 'static {
    fn descriptor() -> ComponentDescriptor
    where
        Self: Sized;
    fn to_properties(&self) -> BTreeMap<String, PropertyValue>;
    fn from_properties(map: &BTreeMap<String, PropertyValue>) -> EngineResult<Self>
    where
        Self: Sized;
}

/// Controlled mutable facade passed into user Rust systems and custom nodes.
pub struct ScriptWorldView<'a> {
    pub world: &'a mut AurexWorld,
    pub dt_seconds: f64,
    pub sim_tick: u64,
}

/// User-authored Rust gameplay or simulation system registered into an engine project.
pub trait CustomSystem: Send + Sync {
    fn name(&self) -> &str;
    fn tick(&mut self, ctx: &mut ScriptWorldView<'_>) -> EngineResult<()>;
}

/// Specification for a user-registered custom Blueprint node implemented in Rust.
#[derive(Debug, Clone)]
pub struct BlueprintNodeSpec {
    pub id: String,
    pub display_name: String,
    pub category: String,
    pub inputs: Vec<(String, aurex_ecs::PropertyKind)>,
    pub outputs: Vec<(String, aurex_ecs::PropertyKind)>,
}

/// Execution context for a custom Rust Blueprint node invocation.
pub struct BlueprintNodeContext<'a> {
    pub entity: Option<EntityUuid>,
    pub inputs: &'a BTreeMap<String, PropertyValue>,
    pub world: &'a mut AurexWorld,
}

#[derive(Debug, Clone)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
}

/// Entrypoint implemented by native Rust engine/gameplay plugins.
pub trait EnginePlugin: Send + Sync {
    fn manifest(&self) -> PluginManifest;
    fn register_components(&self, registry: &mut ComponentRegistry) -> EngineResult<()>;
}

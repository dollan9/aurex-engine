#![forbid(unsafe_code)]

use aurex_core::{AssetId, ComponentTypeId, EngineError, EngineResult, EntityUuid};
use bevy_ecs::prelude::Component;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Supported reflected property types exposed to the Inspector, Blueprints, CLI, MCP, and saves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum PropertyValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    ColorRgba([f32; 4]),
    String(String),
    Enum {
        selected: String,
        variants: Vec<String>,
    },
    EntityRef(Option<EntityUuid>),
    AssetRef(Option<AssetId>),
    List(Vec<PropertyValue>),
    Map(BTreeMap<String, PropertyValue>),
}

impl PropertyValue {
    #[must_use]
    pub fn kind(&self) -> PropertyKind {
        match self {
            Self::Bool(_) => PropertyKind::Bool,
            Self::Int(_) => PropertyKind::Int,
            Self::Float(_) => PropertyKind::Float,
            Self::Vec2(_) => PropertyKind::Vec2,
            Self::Vec3(_) => PropertyKind::Vec3,
            Self::Vec4(_) => PropertyKind::Vec4,
            Self::ColorRgba(_) => PropertyKind::ColorRgba,
            Self::String(_) => PropertyKind::String,
            Self::Enum { .. } => PropertyKind::Enum,
            Self::EntityRef(_) => PropertyKind::EntityRef,
            Self::AssetRef(_) => PropertyKind::AssetRef,
            Self::List(_) => PropertyKind::List,
            Self::Map(_) => PropertyKind::Map,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyKind {
    Bool,
    Int,
    Float,
    Vec2,
    Vec3,
    Vec4,
    ColorRgba,
    String,
    Enum,
    EntityRef,
    AssetRef,
    List,
    Map,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldDescriptor {
    pub name: String,
    pub display_name: String,
    pub kind: PropertyKind,
    pub default_value: PropertyValue,
    pub tooltip: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentDescriptor {
    pub type_id: ComponentTypeId,
    pub display_name: String,
    pub category: String,
    pub description: String,
    pub fields: Vec<FieldDescriptor>,
    pub is_user_defined: bool,
}

impl ComponentDescriptor {
    #[must_use]
    pub fn default_instance(&self) -> ComponentInstance {
        let mut fields = BTreeMap::new();
        for f in &self.fields {
            fields.insert(f.name.clone(), f.default_value.clone());
        }
        ComponentInstance {
            type_id: self.type_id.clone(),
            enabled: true,
            fields,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentInstance {
    pub type_id: ComponentTypeId,
    pub enabled: bool,
    pub fields: BTreeMap<String, PropertyValue>,
}

/// ECS component holding all reflected built-in and user-defined components attached to an entity.
#[derive(Debug, Clone, Default, Component, PartialEq, Serialize, Deserialize)]
pub struct DynamicComponents {
    pub components: BTreeMap<String, ComponentInstance>,
}

impl DynamicComponents {
    pub fn insert(&mut self, instance: ComponentInstance) {
        self.components.insert(instance.type_id.0.clone(), instance);
    }

    #[must_use]
    pub fn get(&self, type_id: &str) -> Option<&ComponentInstance> {
        self.components.get(type_id)
    }

    pub fn get_mut(&mut self, type_id: &str) -> Option<&mut ComponentInstance> {
        self.components.get_mut(type_id)
    }

    pub fn remove(&mut self, type_id: &str) -> Option<ComponentInstance> {
        self.components.remove(type_id)
    }
}

/// Global reflection registry containing built-in engine components, plugin components,
/// and user-created custom Rust/Blueprint components.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComponentRegistry {
    descriptors: BTreeMap<String, ComponentDescriptor>,
}

impl ComponentRegistry {
    #[must_use]
    pub fn with_builtin_components() -> Self {
        let mut reg = Self::default();
        for desc in builtin_descriptors() {
            reg.descriptors.insert(desc.type_id.0.clone(), desc);
        }
        reg
    }

    pub fn register(&mut self, descriptor: ComponentDescriptor) -> EngineResult<()> {
        if descriptor.type_id.0.trim().is_empty() {
            return Err(EngineError::validation("ComponentTypeId cannot be empty"));
        }
        self.descriptors
            .insert(descriptor.type_id.0.clone(), descriptor);
        Ok(())
    }

    #[must_use]
    pub fn get(&self, type_id: &str) -> Option<&ComponentDescriptor> {
        self.descriptors.get(type_id)
    }

    #[must_use]
    pub fn list(&self) -> Vec<&ComponentDescriptor> {
        self.descriptors.values().collect()
    }

    pub fn instantiate(&self, type_id: &str) -> EngineResult<ComponentInstance> {
        let desc = self
            .descriptors
            .get(type_id)
            .ok_or_else(|| EngineError::not_found(format!("Unknown component type: {type_id}")))?;
        Ok(desc.default_instance())
    }

    pub fn validate_field(
        &self,
        type_id: &str,
        field: &str,
        value: &PropertyValue,
    ) -> EngineResult<()> {
        let desc = self
            .descriptors
            .get(type_id)
            .ok_or_else(|| EngineError::not_found(format!("Unknown component type: {type_id}")))?;
        let fdesc = desc
            .fields
            .iter()
            .find(|f| f.name == field)
            .ok_or_else(|| EngineError::not_found(format!("Unknown field {field} on {type_id}")))?;
        if fdesc.kind != value.kind() {
            return Err(EngineError::validation(format!(
                "Type mismatch for {type_id}.{field}: expected {:?}, got {:?}",
                fdesc.kind,
                value.kind()
            )));
        }
        Ok(())
    }
}

fn field(
    name: &str,
    display_name: &str,
    default_value: PropertyValue,
    tooltip: &str,
) -> FieldDescriptor {
    FieldDescriptor {
        name: name.to_string(),
        display_name: display_name.to_string(),
        kind: default_value.kind(),
        default_value,
        tooltip: tooltip.to_string(),
        min: None,
        max: None,
        read_only: false,
    }
}

fn builtin_descriptors() -> Vec<ComponentDescriptor> {
    vec![
        ComponentDescriptor {
            type_id: ComponentTypeId::new("aurex.mesh_renderer"),
            display_name: "Mesh Renderer".to_string(),
            category: "Rendering".to_string(),
            description:
                "Renders a procedural primitive or imported 3D mesh asset with PBR material."
                    .to_string(),
            fields: vec![
                field(
                    "primitive",
                    "Primitive Shape",
                    PropertyValue::Enum {
                        selected: "cube".to_string(),
                        variants: vec![
                            "none".to_string(),
                            "cube".to_string(),
                            "sphere".to_string(),
                            "capsule".to_string(),
                            "cylinder".to_string(),
                            "plane".to_string(),
                            "cone".to_string(),
                        ],
                    },
                    "Fallback procedural mesh when no asset reference is assigned.",
                ),
                field(
                    "mesh_asset",
                    "Mesh Asset",
                    PropertyValue::AssetRef(None),
                    "Imported glTF/GLB/OBJ mesh asset reference.",
                ),
                field(
                    "albedo",
                    "Albedo Color",
                    PropertyValue::ColorRgba([0.78, 0.80, 0.84, 1.0]),
                    "Base surface color.",
                ),
                field(
                    "metallic",
                    "Metallic",
                    PropertyValue::Float(0.1),
                    "Metallic factor [0..1].",
                ),
                field(
                    "roughness",
                    "Roughness",
                    PropertyValue::Float(0.55),
                    "Surface roughness [0..1].",
                ),
                field(
                    "cast_shadows",
                    "Cast Shadows",
                    PropertyValue::Bool(true),
                    "Include mesh in directional shadow map pass.",
                ),
            ],
            is_user_defined: false,
        },
        ComponentDescriptor {
            type_id: ComponentTypeId::new("aurex.light"),
            display_name: "Light".to_string(),
            category: "Rendering".to_string(),
            description: "Directional, point, or spot light source.".to_string(),
            fields: vec![
                field(
                    "kind",
                    "Light Type",
                    PropertyValue::Enum {
                        selected: "point".to_string(),
                        variants: vec![
                            "directional".to_string(),
                            "point".to_string(),
                            "spot".to_string(),
                        ],
                    },
                    "Light emission geometry.",
                ),
                field(
                    "color",
                    "Color",
                    PropertyValue::ColorRgba([1.0, 0.95, 0.88, 1.0]),
                    "Linear light color.",
                ),
                field(
                    "intensity",
                    "Intensity",
                    PropertyValue::Float(3.5),
                    "Radiant intensity multiplier.",
                ),
                field(
                    "range",
                    "Range (m)",
                    PropertyValue::Float(18.0),
                    "Attenuation cutoff radius.",
                ),
            ],
            is_user_defined: false,
        },
        ComponentDescriptor {
            type_id: ComponentTypeId::new("aurex.camera"),
            display_name: "Camera".to_string(),
            category: "Rendering".to_string(),
            description: "Runtime or cutscene camera viewpoint.".to_string(),
            fields: vec![
                field(
                    "fov_deg",
                    "Field of View",
                    PropertyValue::Float(65.0),
                    "Vertical perspective field of view in degrees.",
                ),
                field(
                    "near_plane",
                    "Near Plane",
                    PropertyValue::Float(0.1),
                    "Near clip distance.",
                ),
                field(
                    "far_plane",
                    "Far Plane",
                    PropertyValue::Float(2500.0),
                    "Far clip distance.",
                ),
                field(
                    "primary",
                    "Primary Camera",
                    PropertyValue::Bool(false),
                    "Use as active player camera on Play.",
                ),
            ],
            is_user_defined: false,
        },
        ComponentDescriptor {
            type_id: ComponentTypeId::new("aurex.rigid_body"),
            display_name: "Rigid Body".to_string(),
            category: "Physics".to_string(),
            description: "Dynamic, fixed, or kinematic physics body.".to_string(),
            fields: vec![
                field(
                    "body_type",
                    "Body Type",
                    PropertyValue::Enum {
                        selected: "dynamic".to_string(),
                        variants: vec![
                            "dynamic".to_string(),
                            "static".to_string(),
                            "kinematic".to_string(),
                        ],
                    },
                    "Simulation integration mode.",
                ),
                field(
                    "mass",
                    "Mass (kg)",
                    PropertyValue::Float(10.0),
                    "Mass for dynamic rigid bodies.",
                ),
                field(
                    "gravity_scale",
                    "Gravity Scale",
                    PropertyValue::Float(1.0),
                    "Multiplier applied to world gravity.",
                ),
                field(
                    "ccd",
                    "Continuous Collision",
                    PropertyValue::Bool(false),
                    "Enable swept collision detection for fast objects.",
                ),
            ],
            is_user_defined: false,
        },
        ComponentDescriptor {
            type_id: ComponentTypeId::new("aurex.collider"),
            display_name: "Collider".to_string(),
            category: "Physics".to_string(),
            description: "Collision shape for physics and raycast picking.".to_string(),
            fields: vec![
                field(
                    "shape",
                    "Shape",
                    PropertyValue::Enum {
                        selected: "box".to_string(),
                        variants: vec![
                            "box".to_string(),
                            "sphere".to_string(),
                            "capsule".to_string(),
                            "cylinder".to_string(),
                        ],
                    },
                    "Collider geometry primitive.",
                ),
                field(
                    "half_extents",
                    "Half Extents",
                    PropertyValue::Vec3([0.5, 0.5, 0.5]),
                    "Box half-extents or radius/height parameters.",
                ),
                field(
                    "is_trigger",
                    "Is Trigger",
                    PropertyValue::Bool(false),
                    "Emit overlap events without physical impulse.",
                ),
                field(
                    "collision_layer",
                    "Collision Layer",
                    PropertyValue::Int(1),
                    "Bitmask layer index.",
                ),
            ],
            is_user_defined: false,
        },
        ComponentDescriptor {
            type_id: ComponentTypeId::new("aurex.audio_source"),
            display_name: "Audio Source".to_string(),
            category: "Audio".to_string(),
            description: "2D or 3D spatialized sound emitter.".to_string(),
            fields: vec![
                field(
                    "audio_asset",
                    "Audio Clip",
                    PropertyValue::AssetRef(None),
                    "Audio asset reference.",
                ),
                field(
                    "spatial",
                    "Spatial 3D",
                    PropertyValue::Bool(true),
                    "Attenuate and pan relative to active listener.",
                ),
                field(
                    "volume",
                    "Volume",
                    PropertyValue::Float(0.8),
                    "Linear gain [0..2].",
                ),
                field(
                    "looping",
                    "Loop",
                    PropertyValue::Bool(false),
                    "Repeat playback continuously.",
                ),
            ],
            is_user_defined: false,
        },
        ComponentDescriptor {
            type_id: ComponentTypeId::new("aurex.blueprint"),
            display_name: "Blueprint Attachment".to_string(),
            category: "Scripting".to_string(),
            description: "Attaches a Universal Blueprint visual logic graph to this entity."
                .to_string(),
            fields: vec![
                field(
                    "graph_path",
                    "Blueprint Graph",
                    PropertyValue::String(String::new()),
                    "Relative path to `.aurex_bp.json` graph inside the project.",
                ),
                field(
                    "auto_start",
                    "Run on BeginPlay",
                    PropertyValue::Bool(true),
                    "Trigger BeginPlay automatically when simulation starts.",
                ),
            ],
            is_user_defined: false,
        },
        ComponentDescriptor {
            type_id: ComponentTypeId::new("aurex.rust_script"),
            display_name: "Rust Script".to_string(),
            category: "Scripting".to_string(),
            description: "Attaches a compiled Rust SDK behavior module to this entity.".to_string(),
            fields: vec![
                field(
                    "script_module",
                    "Module Symbol",
                    PropertyValue::String(String::new()),
                    "Rust module path inside `scripts/src/`.",
                ),
                field(
                    "enabled",
                    "Enabled",
                    PropertyValue::Bool(true),
                    "Execute script callbacks during runtime.",
                ),
            ],
            is_user_defined: false,
        },
        ComponentDescriptor {
            type_id: ComponentTypeId::new("aurex.npc_link"),
            display_name: "NPC Profile Link".to_string(),
            category: "Living World".to_string(),
            description: "Links an active 3D entity to its persistent Living World NPC identity."
                .to_string(),
            fields: vec![
                field(
                    "npc_id",
                    "Persistent NPC ID",
                    PropertyValue::EntityRef(None),
                    "Authoritative NPC UUID in the Living World simulation.",
                ),
                field(
                    "brain_graph",
                    "Brain Graph",
                    PropertyValue::String(String::new()),
                    "Relative path to `.aurex_brain.json`.",
                ),
            ],
            is_user_defined: false,
        },
    ]
}

#![forbid(unsafe_code)]

use aurex_core::EntityUuid;
use serde::{Deserialize, Serialize};

/// Motion integration mode for a physics rigid body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyKind {
    /// Fully simulated body affected by gravity, forces, impulses, and collisions.
    Dynamic,
    /// Immovable world geometry such as terrain, floors, and walls.
    Static,
    /// Script- or animation-driven body moved via kinematic target transforms.
    Kinematic,
}

/// Geometric primitive descriptor used to construct a physics collider.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum ColliderShapeDesc {
    /// Axis-aligned box defined by half extents along X, Y, and Z.
    Box { half_extents: [f32; 3] },
    /// Sphere defined by its radius.
    Sphere { radius: f32 },
    /// Vertical capsule aligned along the Y axis.
    Capsule { half_height: f32, radius: f32 },
    /// Vertical cylinder aligned along the Y axis.
    Cylinder { half_height: f32, radius: f32 },
}

/// Configuration descriptor for registering a rigid body in `PhysicsWorld`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PhysicsBodyDesc {
    pub kind: BodyKind,
    pub mass: f32,
    pub gravity_scale: f32,
    pub ccd: bool,
    pub is_trigger: bool,
    pub friction: f32,
    pub restitution: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub can_sleep: bool,
    pub collision_layer: u32,
}

impl Default for PhysicsBodyDesc {
    fn default() -> Self {
        Self {
            kind: BodyKind::Dynamic,
            mass: 1.0,
            gravity_scale: 1.0,
            ccd: false,
            is_trigger: false,
            friction: 0.5,
            restitution: 0.1,
            linear_damping: 0.05,
            angular_damping: 0.05,
            can_sleep: true,
            collision_layer: 1,
        }
    }
}

/// Result returned from a world-space raycast query.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RaycastHit {
    pub entity: Option<EntityUuid>,
    pub distance: f32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
}

/// Event emitted when an entity begins overlapping a sensor/trigger collider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TriggerOverlapEvent {
    pub trigger_entity: EntityUuid,
    pub other_entity: EntityUuid,
}

/// Configuration for a 4-wheel raycast vehicle suspension rig.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VehicleRigConfig {
    pub chassis_entity: EntityUuid,
    pub wheel_offsets: [[f32; 3]; 4],
    pub rest_length: f32,
    pub wheel_radius: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub max_force: f32,
    pub drive_force: f32,
    pub steer_angle_rad: f32,
}

impl VehicleRigConfig {
    /// Creates a standard 4-wheel rig configuration for a given chassis entity.
    #[must_use]
    pub fn standard(chassis_entity: EntityUuid) -> Self {
        Self {
            chassis_entity,
            wheel_offsets: [
                [-0.85, -0.25, -1.3],
                [0.85, -0.25, -1.3],
                [-0.85, -0.25, 1.3],
                [0.85, -0.25, 1.3],
            ],
            rest_length: 0.45,
            wheel_radius: 0.35,
            stiffness: 24_000.0,
            damping: 2_400.0,
            max_force: 18_000.0,
            drive_force: 0.0,
            steer_angle_rad: 0.0,
        }
    }
}

/// Per-wheel raycast suspension contact telemetry produced by `step_vehicle_suspension`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct WheelContact {
    pub grounded: bool,
    pub compression: f32,
    pub suspension_force: f32,
    pub hit_point: [f32; 3],
    pub hit_normal: [f32; 3],
}

/// Descriptor for a single articulated limb in a ragdoll chain.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RagdollLimbDesc {
    pub entity: EntityUuid,
    pub offset: [f32; 3],
    pub collider: ColliderShapeDesc,
    pub mass: f32,
    pub swing_limit_rad: f32,
}

#![forbid(unsafe_code)]

//! Rapier3D physics integration for Aurex Engine.
//!
//! Provides rigid body simulation, spatial raycasting, trigger overlap events,
//! bidirectional ECS transform synchronization, Physics LOD sleeping,
//! 4-wheel raycast vehicle suspension, and articulated ragdoll chains.

pub mod types;
pub mod world;

pub use types::{
    BodyKind, ColliderShapeDesc, PhysicsBodyDesc, RagdollLimbDesc, RaycastHit, TriggerOverlapEvent,
    VehicleRigConfig, WheelContact,
};
pub use world::PhysicsWorld;

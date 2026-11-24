#![forbid(unsafe_code)]

use aurex_core::EntityUuid;
use bevy_ecs::prelude::Component;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Persistent metadata attached to every entity in a world or scene.
#[derive(Debug, Clone, Component, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityMeta {
    pub uuid: EntityUuid,
    pub name: String,
    pub enabled: bool,
    pub tags: Vec<String>,
    pub layer: String,
    pub prefab_id: Option<String>,
}

impl EntityMeta {
    #[must_use]
    pub fn new(uuid: EntityUuid, name: impl Into<String>) -> Self {
        Self {
            uuid,
            name: name.into(),
            enabled: true,
            tags: Vec::new(),
            layer: "Default".to_string(),
            prefab_id: None,
        }
    }
}

/// 3D spatial transform stored in world/local space.
#[derive(Debug, Clone, Copy, Component, PartialEq, Serialize, Deserialize)]
pub struct Transform3D {
    pub position: [f32; 3],
    /// Euler XYZ degrees for editor-friendly deterministic inspection, synced with quaternion helpers.
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Transform3D {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl Transform3D {
    #[must_use]
    pub fn from_translation(x: f32, y: f32, z: f32) -> Self {
        Self {
            position: [x, y, z],
            ..Self::default()
        }
    }

    #[must_use]
    pub fn position_vec3(&self) -> Vec3 {
        Vec3::from_array(self.position)
    }

    #[must_use]
    pub fn scale_vec3(&self) -> Vec3 {
        Vec3::from_array(self.scale)
    }

    #[must_use]
    pub fn rotation_quat(&self) -> Quat {
        Quat::from_euler(
            glam::EulerRot::YXZ,
            self.rotation_deg[1].to_radians(),
            self.rotation_deg[0].to_radians(),
            self.rotation_deg[2].to_radians(),
        )
    }

    #[must_use]
    pub fn model_matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(
            self.scale_vec3(),
            self.rotation_quat(),
            self.position_vec3(),
        )
    }
}

/// Persistent parent/child relationship expressed with stable EntityUuids.
#[derive(Debug, Clone, Default, Component, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hierarchy {
    pub parent: Option<EntityUuid>,
    pub children: Vec<EntityUuid>,
}

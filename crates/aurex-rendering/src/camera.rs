#![forbid(unsafe_code)]

use glam::{Mat4, Vec3, Vec4};
use serde::{Deserialize, Serialize};

/// Projection mode for a 3D viewport or runtime camera.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum CameraProjection {
    Perspective {
        fov_deg: f32,
        near: f32,
        far: f32,
    },
    Orthographic {
        half_height: f32,
        near: f32,
        far: f32,
    },
}

impl Default for CameraProjection {
    fn default() -> Self {
        Self::Perspective {
            fov_deg: 65.0,
            near: 0.1,
            far: 2500.0,
        }
    }
}

/// Interaction and orientation preset for the viewport camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CameraMode {
    #[default]
    FreeFly,
    Orbit,
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
}

/// Shading and diagnostic visualization mode for the 3D viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum RenderMode {
    #[default]
    Lit,
    Unlit,
    Wireframe,
    CollisionView,
    NavigationView,
}

/// Stateful 3D viewport camera supporting free-fly, orbit, and axis-aligned orthographic presets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewportCamera {
    pub position: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub orbit_target: [f32; 3],
    pub orbit_distance: f32,
    pub mode: CameraMode,
    pub projection: CameraProjection,
}

impl Default for ViewportCamera {
    fn default() -> Self {
        Self {
            position: [0.0, 3.0, 8.0],
            yaw_deg: 0.0,
            pitch_deg: -15.0,
            orbit_target: [0.0, 0.5, 0.0],
            orbit_distance: 8.5,
            mode: CameraMode::FreeFly,
            projection: CameraProjection::default(),
        }
    }
}

impl ViewportCamera {
    /// Compute the normalized forward direction vector from camera mode or yaw/pitch angles.
    #[must_use]
    pub fn forward(&self) -> Vec3 {
        match self.mode {
            CameraMode::Top => Vec3::NEG_Y,
            CameraMode::Bottom => Vec3::Y,
            CameraMode::Front => Vec3::NEG_Z,
            CameraMode::Back => Vec3::Z,
            CameraMode::Left => Vec3::X,
            CameraMode::Right => Vec3::NEG_X,
            CameraMode::FreeFly | CameraMode::Orbit => {
                let yaw = self.yaw_deg.to_radians();
                let pitch = self.pitch_deg.clamp(-89.5, 89.5).to_radians();
                Vec3::new(
                    yaw.sin() * pitch.cos(),
                    pitch.sin(),
                    -yaw.cos() * pitch.cos(),
                )
                .normalize_or_zero()
            }
        }
    }

    /// Compute the normalized world-space up vector matching the active camera mode.
    #[must_use]
    pub fn up_hint(&self) -> Vec3 {
        match self.mode {
            CameraMode::Top => Vec3::NEG_Z,
            CameraMode::Bottom => Vec3::Z,
            CameraMode::Front
            | CameraMode::Back
            | CameraMode::Left
            | CameraMode::Right
            | CameraMode::FreeFly
            | CameraMode::Orbit => Vec3::Y,
        }
    }

    /// Compute the normalized right direction vector.
    #[must_use]
    pub fn right(&self) -> Vec3 {
        let fwd = self.forward();
        let right = fwd.cross(self.up_hint());
        if right.length_squared() > 1e-6 {
            right.normalize()
        } else {
            Vec3::X
        }
    }

    /// Compute the normalized camera up vector orthogonal to forward and right.
    #[must_use]
    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward()).normalize_or_zero()
    }

    /// Effective eye position in world space, accounting for orbit and axis preset modes.
    #[must_use]
    pub fn effective_position(&self) -> Vec3 {
        match self.mode {
            CameraMode::FreeFly => Vec3::from_array(self.position),
            CameraMode::Orbit
            | CameraMode::Top
            | CameraMode::Bottom
            | CameraMode::Front
            | CameraMode::Back
            | CameraMode::Left
            | CameraMode::Right => {
                let target = Vec3::from_array(self.orbit_target);
                let dist = self.orbit_distance.max(0.1);
                target - self.forward() * dist
            }
        }
    }

    /// Aim a `FreeFly` or `Orbit` camera toward a world-space target point.
    pub fn look_at(&mut self, target: [f32; 3]) {
        let eye = Vec3::from_array(self.position);
        let tgt = Vec3::from_array(target);
        let dir = (tgt - eye).normalize_or_zero();
        if dir.length_squared() > 1e-6 {
            self.pitch_deg = dir.y.clamp(-0.999, 0.999).asin().to_degrees();
            self.yaw_deg = dir.x.atan2(-dir.z).to_degrees();
        }
        self.orbit_target = target;
        let dist = (tgt - eye).length();
        if dist > 0.1 {
            self.orbit_distance = dist;
        }
    }

    /// Build the right-handed view matrix.
    #[must_use]
    pub fn view_matrix(&self) -> Mat4 {
        let eye = self.effective_position();
        let fwd = self.forward();
        let target = eye + fwd;
        glam::camera::rh::view::look_at_mat4(eye, target, self.up_hint())
    }

    /// Build the projection matrix for `wgpu` `[0, 1]` NDC depth range with Y-up.
    #[must_use]
    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        let safe_aspect = if aspect.is_finite() && aspect > 0.01 {
            aspect
        } else {
            1.0
        };
        match self.projection {
            CameraProjection::Perspective { fov_deg, near, far } => {
                let safe_fov = fov_deg.clamp(5.0, 170.0).to_radians();
                let safe_near = near.max(0.001);
                let safe_far = far.max(safe_near + 0.1);
                glam::camera::rh::proj::directx::perspective(
                    safe_fov,
                    safe_aspect,
                    safe_near,
                    safe_far,
                )
            }
            CameraProjection::Orthographic {
                half_height,
                near,
                far,
            } => {
                let safe_half_h = half_height.max(0.01);
                let safe_half_w = safe_half_h * safe_aspect;
                let safe_near = near.min(far - 0.1);
                let safe_far = far.max(safe_near + 0.1);
                glam::camera::rh::proj::directx::orthographic(
                    -safe_half_w,
                    safe_half_w,
                    -safe_half_h,
                    safe_half_h,
                    safe_near,
                    safe_far,
                )
            }
        }
    }

    /// Combined view-projection matrix.
    #[must_use]
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.projection_matrix(aspect) * self.view_matrix()
    }

    /// Unproject normalized device coordinates `[-1, 1]` into a world-space `(origin, direction)` ray.
    #[must_use]
    pub fn screen_ray(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> ([f32; 3], [f32; 3]) {
        let inv_vp = self.view_proj(aspect).inverse();
        let near_clip = inv_vp * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let far_clip = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);

        let near_world = if near_clip.w.abs() > 1e-6 {
            near_clip.truncate() / near_clip.w
        } else {
            self.effective_position()
        };
        let far_world = if far_clip.w.abs() > 1e-6 {
            far_clip.truncate() / far_clip.w
        } else {
            near_world + self.forward()
        };

        let dir = (far_world - near_world).normalize_or_zero();
        (near_world.to_array(), dir.to_array())
    }
}

/// Plane equation `normal.dot(p) + d >= 0` defining the inside half-space of a frustum plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrustumPlane {
    pub normal: Vec3,
    pub d: f32,
}

impl FrustumPlane {
    fn from_vec4(v: Vec4) -> Self {
        let normal = v.truncate();
        let len = normal.length();
        if len > 1e-8 {
            Self {
                normal: normal / len,
                d: v.w / len,
            }
        } else {
            Self {
                normal: Vec3::Z,
                d: 0.0,
            }
        }
    }
}

/// Six-plane view frustum extracted from a `wgpu` `[0, 1]` depth view-projection matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frustum {
    pub planes: [FrustumPlane; 6],
}

impl Frustum {
    /// Extract left, right, bottom, top, near, and far frustum planes using Gribb-Hartmann.
    #[must_use]
    pub fn from_view_proj(view_proj: Mat4) -> Self {
        let r0 = view_proj.row(0);
        let r1 = view_proj.row(1);
        let r2 = view_proj.row(2);
        let r3 = view_proj.row(3);

        Self {
            planes: [
                FrustumPlane::from_vec4(r3 + r0), // Left
                FrustumPlane::from_vec4(r3 - r0), // Right
                FrustumPlane::from_vec4(r3 + r1), // Bottom
                FrustumPlane::from_vec4(r3 - r1), // Top
                FrustumPlane::from_vec4(r2),      // Near ([0, 1] clip depth)
                FrustumPlane::from_vec4(r3 - r2), // Far
            ],
        }
    }

    /// Test whether an axis-aligned bounding box intersects or lies inside the frustum.
    #[must_use]
    pub fn intersects_aabb(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        if !min.iter().chain(max.iter()).all(|v| v.is_finite()) {
            return false;
        }
        for plane in &self.planes {
            let p_vertex = Vec3::new(
                if plane.normal.x >= 0.0 {
                    max[0]
                } else {
                    min[0]
                },
                if plane.normal.y >= 0.0 {
                    max[1]
                } else {
                    min[1]
                },
                if plane.normal.z >= 0.0 {
                    max[2]
                } else {
                    min[2]
                },
            );
            if plane.normal.dot(p_vertex) + plane.d < 0.0 {
                return false;
            }
        }
        true
    }
}

#![forbid(unsafe_code)]

use aurex_assets::MeshData;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

/// Interleaved GPU vertex matching `shaders/pbr.wgsl`.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Pod, Zeroable)]
pub struct GpuVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

const GPU_VERTEX_ATTRS: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];

impl GpuVertex {
    #[must_use]
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &GPU_VERTEX_ATTRS,
        }
    }
}

/// Colored line-list vertex matching `shaders/lines.wgsl`.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Pod, Zeroable)]
pub struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

const LINE_VERTEX_ATTRS: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];

impl LineVertex {
    #[must_use]
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &LINE_VERTEX_ATTRS,
        }
    }
}

/// Built-in procedural mesh primitive shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrimitiveKind {
    Cube,
    Sphere,
    Capsule,
    Cylinder,
    Plane,
    Cone,
}

impl PrimitiveKind {
    /// Total number of built-in primitive variants.
    pub const COUNT: usize = 6;

    /// Parse a primitive shape name from component metadata (e.g. `"cube"`, `"sphere"`).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "cube" => Some(Self::Cube),
            "sphere" => Some(Self::Sphere),
            "capsule" => Some(Self::Capsule),
            "cylinder" => Some(Self::Cylinder),
            "plane" => Some(Self::Plane),
            "cone" => Some(Self::Cone),
            _ => None,
        }
    }

    /// Parse a canonical primitive cache key (e.g. `"primitive:cube"`).
    #[must_use]
    pub fn from_cache_key(key: &str) -> Option<Self> {
        match key {
            "primitive:cube" => Some(Self::Cube),
            "primitive:sphere" => Some(Self::Sphere),
            "primitive:capsule" => Some(Self::Capsule),
            "primitive:cylinder" => Some(Self::Cylinder),
            "primitive:plane" => Some(Self::Plane),
            "primitive:cone" => Some(Self::Cone),
            _ => None,
        }
    }

    /// Dense array index in `0..Self::COUNT`.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Cube => 0,
            Self::Sphere => 1,
            Self::Capsule => 2,
            Self::Cylinder => 3,
            Self::Plane => 4,
            Self::Cone => 5,
        }
    }

    #[must_use]
    pub fn cache_key(self) -> &'static str {
        match self {
            Self::Cube => "primitive:cube",
            Self::Sphere => "primitive:sphere",
            Self::Capsule => "primitive:capsule",
            Self::Cylinder => "primitive:cylinder",
            Self::Plane => "primitive:plane",
            Self::Cone => "primitive:cone",
        }
    }

    /// Local-space conservative bounding box `(min, max)` matching `build_primitive_mesh(self)`.
    #[must_use]
    pub const fn local_bounds(self) -> ([f32; 3], [f32; 3]) {
        match self {
            Self::Cube | Self::Sphere | Self::Cylinder | Self::Cone => {
                ([-0.5, -0.5, -0.5], [0.5, 0.5, 0.5])
            }
            Self::Capsule => ([-0.5, -1.0, -0.5], [0.5, 1.0, 0.5]),
            Self::Plane => ([-0.5, 0.0, -0.5], [0.5, 0.0, 0.5]),
        }
    }
}

/// Transform gizmo visualization mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GizmoMode {
    Move,
    Rotate,
    Scale,
}

impl GizmoMode {
    #[must_use]
    pub fn parse(mode: &str) -> Option<Self> {
        match mode.trim().to_ascii_lowercase().as_str() {
            "move" | "translate" => Some(Self::Move),
            "rotate" => Some(Self::Rotate),
            "scale" => Some(Self::Scale),
            _ => None,
        }
    }
}

/// Convert CPU `MeshData` into interleaved GPU vertices.
#[must_use]
pub fn mesh_to_gpu_vertices(mesh: &MeshData) -> Vec<GpuVertex> {
    let mut out = Vec::with_capacity(mesh.positions.len());
    for (idx, pos) in mesh.positions.iter().enumerate() {
        let normal = mesh.normals.get(idx).copied().unwrap_or([0.0, 1.0, 0.0]);
        let uv = mesh.uvs.get(idx).copied().unwrap_or([0.0, 0.0]);
        out.push(GpuVertex {
            position: *pos,
            normal,
            uv,
        });
    }
    out
}

/// Build a procedural primitive `MeshData` centered at the origin with unit scale.
#[must_use]
pub fn build_primitive_mesh(kind: PrimitiveKind) -> MeshData {
    match kind {
        PrimitiveKind::Cube => build_cube(),
        PrimitiveKind::Sphere => build_uv_sphere(0.5, 16, 24),
        PrimitiveKind::Capsule => build_capsule(0.5, 1.0, 10, 20),
        PrimitiveKind::Cylinder => build_cylinder(0.5, 1.0, 24),
        PrimitiveKind::Plane => build_plane(1.0, 1.0),
        PrimitiveKind::Cone => build_cone(0.5, 1.0, 24),
    }
}

fn finalize_mesh(
    name: &str,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
) -> MeshData {
    let (bounding_min, bounding_max) = compute_bounds(&positions);
    MeshData {
        positions,
        normals,
        uvs,
        indices,
        submesh_names: vec![name.to_string()],
        has_skeleton: false,
        bone_names: Vec::new(),
        bounding_min,
        bounding_max,
    }
}

fn compute_bounds(positions: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    if positions.is_empty() {
        return ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
    }
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in positions {
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    (min, max)
}

fn build_plane(width: f32, depth: f32) -> MeshData {
    let hw = width * 0.5;
    let hd = depth * 0.5;
    let positions = vec![
        [-hw, 0.0, -hd],
        [-hw, 0.0, hd],
        [hw, 0.0, hd],
        [hw, 0.0, -hd],
    ];
    let normals = vec![[0.0, 1.0, 0.0]; 4];
    let uvs = vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
    let indices = vec![0, 1, 2, 0, 2, 3];
    finalize_mesh("plane", positions, normals, uvs, indices)
}

fn build_cube() -> MeshData {
    let h = 0.5;
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        // +Z front
        (
            [0.0, 0.0, 1.0],
            [[-h, -h, h], [h, -h, h], [h, h, h], [-h, h, h]],
        ),
        // -Z back
        (
            [0.0, 0.0, -1.0],
            [[h, -h, -h], [-h, -h, -h], [-h, h, -h], [h, h, -h]],
        ),
        // +X right
        (
            [1.0, 0.0, 0.0],
            [[h, -h, h], [h, -h, -h], [h, h, -h], [h, h, h]],
        ),
        // -X left
        (
            [-1.0, 0.0, 0.0],
            [[-h, -h, -h], [-h, -h, h], [-h, h, h], [-h, h, -h]],
        ),
        // +Y top
        (
            [0.0, 1.0, 0.0],
            [[-h, h, h], [h, h, h], [h, h, -h], [-h, h, -h]],
        ),
        // -Y bottom
        (
            [0.0, -1.0, 0.0],
            [[-h, -h, -h], [h, -h, -h], [h, -h, h], [-h, -h, h]],
        ),
    ];

    let mut positions = Vec::with_capacity(24);
    let mut normals = Vec::with_capacity(24);
    let mut uvs = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);

    for (face_idx, (normal, corners)) in faces.iter().enumerate() {
        let base = (face_idx as u32) * 4;
        positions.extend_from_slice(corners);
        normals.extend_from_slice(&[*normal; 4]);
        uvs.extend_from_slice(&[[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    finalize_mesh("cube", positions, normals, uvs, indices)
}

fn build_uv_sphere(radius: f32, rings: u32, sectors: u32) -> MeshData {
    let rings = rings.max(4);
    let sectors = sectors.max(6);
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = v * std::f32::consts::PI;
        let sin_phi = phi.sin();
        let cos_phi = phi.cos();

        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * TAU;
            let nx = sin_phi * theta.cos();
            let ny = cos_phi;
            let nz = sin_phi * theta.sin();

            positions.push([nx * radius, ny * radius, nz * radius]);
            normals.push([nx, ny, nz]);
            uvs.push([u, v]);
        }
    }

    let stride = sectors + 1;
    for r in 0..rings {
        for s in 0..sectors {
            let a = r * stride + s;
            let b = a + stride;
            let c = b + 1;
            let d = a + 1;

            if r != 0 {
                indices.extend_from_slice(&[a, d, b]);
            }
            if r + 1 != rings {
                indices.extend_from_slice(&[d, c, b]);
            }
        }
    }

    finalize_mesh("sphere", positions, normals, uvs, indices)
}

fn build_capsule(radius: f32, cylinder_height: f32, hemi_rings: u32, sectors: u32) -> MeshData {
    let hemi_rings = hemi_rings.max(3);
    let sectors = sectors.max(6);
    let half_cyl = cylinder_height * 0.5;
    let total_rings = hemi_rings * 2 + 1;

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    for r in 0..=total_rings {
        let (y_center, phi) = if r <= hemi_rings {
            let t = r as f32 / hemi_rings as f32;
            (half_cyl, t * std::f32::consts::FRAC_PI_2)
        } else {
            let t = (r - hemi_rings - 1) as f32 / hemi_rings as f32;
            (
                -half_cyl,
                std::f32::consts::FRAC_PI_2 + t * std::f32::consts::FRAC_PI_2,
            )
        };
        let sin_phi = phi.sin();
        let cos_phi = phi.cos();
        let v = r as f32 / total_rings as f32;

        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * TAU;
            let nx = sin_phi * theta.cos();
            let ny = cos_phi;
            let nz = sin_phi * theta.sin();

            positions.push([nx * radius, y_center + ny * radius, nz * radius]);
            normals.push([nx, ny, nz]);
            uvs.push([u, v]);
        }
    }

    let stride = sectors + 1;
    for r in 0..total_rings {
        for s in 0..sectors {
            let a = r * stride + s;
            let b = a + stride;
            let c = b + 1;
            let d = a + 1;
            indices.extend_from_slice(&[a, d, b, d, c, b]);
        }
    }

    finalize_mesh("capsule", positions, normals, uvs, indices)
}

fn build_cylinder(radius: f32, height: f32, sectors: u32) -> MeshData {
    let sectors = sectors.max(6);
    let half_h = height * 0.5;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    // Side wall ring pair
    for s in 0..=sectors {
        let u = s as f32 / sectors as f32;
        let theta = u * TAU;
        let nx = theta.cos();
        let nz = theta.sin();
        positions.push([nx * radius, half_h, nz * radius]);
        normals.push([nx, 0.0, nz]);
        uvs.push([u, 0.0]);

        positions.push([nx * radius, -half_h, nz * radius]);
        normals.push([nx, 0.0, nz]);
        uvs.push([u, 1.0]);
    }
    for s in 0..sectors {
        let a = s * 2;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        indices.extend_from_slice(&[a, c, b, c, d, b]);
    }

    // Top cap (+Y)
    let top_center_idx = positions.len() as u32;
    positions.push([0.0, half_h, 0.0]);
    normals.push([0.0, 1.0, 0.0]);
    uvs.push([0.5, 0.5]);
    for s in 0..=sectors {
        let theta = (s as f32 / sectors as f32) * TAU;
        let x = theta.cos() * radius;
        let z = theta.sin() * radius;
        positions.push([x, half_h, z]);
        normals.push([0.0, 1.0, 0.0]);
        uvs.push([theta.cos() * 0.5 + 0.5, theta.sin() * 0.5 + 0.5]);
    }
    for s in 0..sectors {
        indices.extend_from_slice(&[
            top_center_idx,
            top_center_idx + 1 + s + 1,
            top_center_idx + 1 + s,
        ]);
    }

    // Bottom cap (-Y)
    let bot_center_idx = positions.len() as u32;
    positions.push([0.0, -half_h, 0.0]);
    normals.push([0.0, -1.0, 0.0]);
    uvs.push([0.5, 0.5]);
    for s in 0..=sectors {
        let theta = (s as f32 / sectors as f32) * TAU;
        let x = theta.cos() * radius;
        let z = theta.sin() * radius;
        positions.push([x, -half_h, z]);
        normals.push([0.0, -1.0, 0.0]);
        uvs.push([theta.cos() * 0.5 + 0.5, theta.sin() * 0.5 + 0.5]);
    }
    for s in 0..sectors {
        indices.extend_from_slice(&[
            bot_center_idx,
            bot_center_idx + 1 + s,
            bot_center_idx + 1 + s + 1,
        ]);
    }

    finalize_mesh("cylinder", positions, normals, uvs, indices)
}

fn build_cone(radius: f32, height: f32, sectors: u32) -> MeshData {
    let sectors = sectors.max(6);
    let half_h = height * 0.5;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    let slope = radius / height.max(1e-4);
    for s in 0..=sectors {
        let u = s as f32 / sectors as f32;
        let theta = u * TAU;
        let cos_t = theta.cos();
        let sin_t = theta.sin();
        let n = Vec3::new(cos_t, slope, sin_t)
            .normalize_or_zero()
            .to_array();

        positions.push([0.0, half_h, 0.0]);
        normals.push(n);
        uvs.push([u, 0.0]);

        positions.push([cos_t * radius, -half_h, sin_t * radius]);
        normals.push(n);
        uvs.push([u, 1.0]);
    }

    for s in 0..sectors {
        let apex = s * 2;
        let base_a = apex + 1;
        let base_b = apex + 3;
        indices.extend_from_slice(&[apex, base_b, base_a]);
    }

    // Bottom cap
    let bot_center = positions.len() as u32;
    positions.push([0.0, -half_h, 0.0]);
    normals.push([0.0, -1.0, 0.0]);
    uvs.push([0.5, 0.5]);
    for s in 0..=sectors {
        let theta = (s as f32 / sectors as f32) * TAU;
        positions.push([theta.cos() * radius, -half_h, theta.sin() * radius]);
        normals.push([0.0, -1.0, 0.0]);
        uvs.push([theta.cos() * 0.5 + 0.5, theta.sin() * 0.5 + 0.5]);
    }
    for s in 0..sectors {
        indices.extend_from_slice(&[bot_center, bot_center + 1 + s, bot_center + 1 + s + 1]);
    }

    finalize_mesh("cone", positions, normals, uvs, indices)
}

/// Generate a world-space XZ studio reference grid as line segments with soft horizon edge fade.
#[must_use]
pub fn build_grid_lines(half_extent: i32, spacing: f32, major_every: i32) -> Vec<LineVertex> {
    let extent = half_extent.max(1);
    let step = spacing.max(0.05);
    let major = major_every.max(1);
    let max_coord = extent as f32 * step;
    let minor_col = [0.20, 0.22, 0.27, 0.45];
    let major_col = [0.31, 0.35, 0.43, 0.72];
    let x_axis_col = [0.84, 0.30, 0.34, 0.92];
    let z_axis_col = [0.35, 0.56, 0.96, 0.92];
    let edge_fade = [0.10, 0.12, 0.16, 0.0];
    let y = 0.005_f32;

    let mut lines = Vec::new();
    for i in -extent..=extent {
        let c = i as f32 * step;
        let radial = (i.unsigned_abs() as f32 / extent as f32).clamp(0.0, 1.0);
        let fade = 1.0 - radial * radial * 0.55;
        let tint = |base: [f32; 4]| -> [f32; 4] {
            [
                edge_fade[0] + (base[0] - edge_fade[0]) * fade,
                edge_fade[1] + (base[1] - edge_fade[1]) * fade,
                edge_fade[2] + (base[2] - edge_fade[2]) * fade,
                base[3] * fade,
            ]
        };

        let col_z = if i == 0 {
            z_axis_col
        } else if i % major == 0 {
            tint(major_col)
        } else {
            tint(minor_col)
        };
        lines.push(LineVertex {
            position: [c, y, -max_coord],
            color: edge_fade,
        });
        lines.push(LineVertex {
            position: [c, y, 0.0],
            color: col_z,
        });
        lines.push(LineVertex {
            position: [c, y, 0.0],
            color: col_z,
        });
        lines.push(LineVertex {
            position: [c, y, max_coord],
            color: edge_fade,
        });

        let col_x = if i == 0 {
            x_axis_col
        } else if i % major == 0 {
            tint(major_col)
        } else {
            tint(minor_col)
        };
        lines.push(LineVertex {
            position: [-max_coord, y, c],
            color: edge_fade,
        });
        lines.push(LineVertex {
            position: [0.0, y, c],
            color: col_x,
        });
        lines.push(LineVertex {
            position: [0.0, y, c],
            color: col_x,
        });
        lines.push(LineVertex {
            position: [max_coord, y, c],
            color: edge_fade,
        });
    }
    lines
}

/// Generate transform gizmo lines at `origin` with X=red, Y=green, Z=blue.
#[must_use]
pub fn build_gizmo_lines(origin: [f32; 3], mode: GizmoMode, scale: f32) -> Vec<LineVertex> {
    let s = scale.max(0.1);
    let o = Vec3::from_array(origin);
    let red = [0.95, 0.22, 0.22, 1.0];
    let green = [0.22, 0.90, 0.32, 1.0];
    let blue = [0.24, 0.52, 0.98, 1.0];

    let mut out = Vec::new();
    match mode {
        GizmoMode::Move => {
            let axes = [
                (Vec3::X, Vec3::Y, Vec3::Z, red),
                (Vec3::Y, Vec3::X, Vec3::Z, green),
                (Vec3::Z, Vec3::X, Vec3::Y, blue),
            ];
            for (axis, ortho_a, ortho_b, color) in axes {
                let tip = o + axis * s;
                let head_base = o + axis * (s * 0.82);
                let wing = s * 0.08;
                out.push(LineVertex {
                    position: o.to_array(),
                    color,
                });
                out.push(LineVertex {
                    position: tip.to_array(),
                    color,
                });
                for offset in [
                    ortho_a * wing,
                    -ortho_a * wing,
                    ortho_b * wing,
                    -ortho_b * wing,
                ] {
                    out.push(LineVertex {
                        position: tip.to_array(),
                        color,
                    });
                    out.push(LineVertex {
                        position: (head_base + offset).to_array(),
                        color,
                    });
                }
            }
        }
        GizmoMode::Rotate => {
            let segments = 32_u32;
            let planes = [
                (Vec3::Y, Vec3::Z, red),   // X-axis ring in YZ plane
                (Vec3::X, Vec3::Z, green), // Y-axis ring in XZ plane
                (Vec3::X, Vec3::Y, blue),  // Z-axis ring in XY plane
            ];
            for (u, v, color) in planes {
                for i in 0..segments {
                    let a0 = (i as f32 / segments as f32) * TAU;
                    let a1 = ((i + 1) as f32 / segments as f32) * TAU;
                    let p0 = o + (u * a0.cos() + v * a0.sin()) * s;
                    let p1 = o + (u * a1.cos() + v * a1.sin()) * s;
                    out.push(LineVertex {
                        position: p0.to_array(),
                        color,
                    });
                    out.push(LineVertex {
                        position: p1.to_array(),
                        color,
                    });
                }
            }
        }
        GizmoMode::Scale => {
            let axes = [
                (Vec3::X, Vec3::Y, Vec3::Z, red),
                (Vec3::Y, Vec3::X, Vec3::Z, green),
                (Vec3::Z, Vec3::X, Vec3::Y, blue),
            ];
            let box_half = s * 0.07;
            for (axis, ortho_a, ortho_b, color) in axes {
                let tip = o + axis * s;
                out.push(LineVertex {
                    position: o.to_array(),
                    color,
                });
                out.push(LineVertex {
                    position: tip.to_array(),
                    color,
                });
                // Small cross-cap at axis tip
                for dir in [ortho_a, ortho_b, axis] {
                    out.push(LineVertex {
                        position: (tip - dir * box_half).to_array(),
                        color,
                    });
                    out.push(LineVertex {
                        position: (tip + dir * box_half).to_array(),
                        color,
                    });
                }
            }
        }
    }
    out
}

/// Build wireframe edges for an axis-aligned bounding box.
#[must_use]
pub fn build_aabb_lines(min: [f32; 3], max: [f32; 3], color: [f32; 4]) -> Vec<LineVertex> {
    let corners = [
        [min[0], min[1], min[2]],
        [max[0], min[1], min[2]],
        [max[0], max[1], min[2]],
        [min[0], max[1], min[2]],
        [min[0], min[1], max[2]],
        [max[0], min[1], max[2]],
        [max[0], max[1], max[2]],
        [min[0], max[1], max[2]],
    ];
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let mut lines = Vec::with_capacity(edges.len() * 2);
    for (a, b) in edges {
        lines.push(LineVertex {
            position: corners[a],
            color,
        });
        lines.push(LineVertex {
            position: corners[b],
            color,
        });
    }
    lines
}

/// Build triangle-edge wireframe lines for a mesh transformed by `model`.
#[must_use]
pub fn build_wireframe_lines(mesh: &MeshData, model: Mat4, color: [f32; 4]) -> Vec<LineVertex> {
    let mut lines = Vec::with_capacity(mesh.indices.len() * 2);
    for tri in mesh.indices.as_chunks::<3>().0 {
        let Some(p0) = mesh.positions.get(tri[0] as usize) else {
            continue;
        };
        let Some(p1) = mesh.positions.get(tri[1] as usize) else {
            continue;
        };
        let Some(p2) = mesh.positions.get(tri[2] as usize) else {
            continue;
        };
        let w0 = model.transform_point3(Vec3::from_array(*p0)).to_array();
        let w1 = model.transform_point3(Vec3::from_array(*p1)).to_array();
        let w2 = model.transform_point3(Vec3::from_array(*p2)).to_array();
        for (a, b) in [(w0, w1), (w1, w2), (w2, w0)] {
            lines.push(LineVertex { position: a, color });
            lines.push(LineVertex { position: b, color });
        }
    }
    lines
}

/// Transform a local-space AABB into a conservative world-space AABB using center/half-extent projection.
#[must_use]
pub fn transform_aabb(min: [f32; 3], max: [f32; 3], model: Mat4) -> ([f32; 3], [f32; 3]) {
    let min_v = Vec3::from_array(min);
    let max_v = Vec3::from_array(max);
    if !min_v.is_finite() || !max_v.is_finite() || !model.is_finite() {
        return ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
    }
    let center = (min_v + max_v) * 0.5;
    let half = (max_v - min_v) * 0.5;
    let world_center = model.transform_point3(center);
    let world_half = model.x_axis.truncate().abs() * half.x
        + model.y_axis.truncate().abs() * half.y
        + model.z_axis.truncate().abs() * half.z;
    (
        (world_center - world_half).to_array(),
        (world_center + world_half).to_array(),
    )
}

/// Slab-method ray-AABB intersection returning the nearest non-negative hit distance `t`.
#[must_use]
pub fn ray_aabb_intersect(
    ray_origin: [f32; 3],
    ray_dir: [f32; 3],
    min: [f32; 3],
    max: [f32; 3],
) -> Option<f32> {
    let mut t_min = 0.0_f32;
    let mut t_max = f32::INFINITY;

    for axis in 0..3 {
        let dir = ray_dir[axis];
        let origin = ray_origin[axis];
        if dir.abs() < 1e-8 {
            if origin < min[axis] || origin > max[axis] {
                return None;
            }
        } else {
            let inv_d = 1.0 / dir;
            let mut t0 = (min[axis] - origin) * inv_d;
            let mut t1 = (max[axis] - origin) * inv_d;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            t_min = t_min.max(t0);
            t_max = t_max.min(t1);
            if t_max < t_min {
                return None;
            }
        }
    }

    if t_max >= 0.0 {
        Some(t_min.max(0.0))
    } else {
        None
    }
}

/// Distance-based mesh level-of-detail selector (`0` = highest detail, `3` = lowest).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MeshLodSelector {
    pub thresholds: [f32; 3],
}

impl Default for MeshLodSelector {
    fn default() -> Self {
        Self {
            thresholds: [25.0, 75.0, 175.0],
        }
    }
}

impl MeshLodSelector {
    /// Select LOD index `0..=3` given camera-to-object distance in meters.
    #[must_use]
    pub fn select_lod(&self, distance_m: f32) -> u8 {
        if distance_m < self.thresholds[0] {
            0
        } else if distance_m < self.thresholds[1] {
            1
        } else if distance_m < self.thresholds[2] {
            2
        } else {
            3
        }
    }
}

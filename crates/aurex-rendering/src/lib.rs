#![forbid(unsafe_code)]
//! Hardware-accelerated `wgpu` 3D PBR renderer, camera math, procedural geometry, and materials.

pub mod camera;
pub mod geometry;
pub mod materials;
pub mod renderer;

pub use camera::{CameraMode, CameraProjection, Frustum, FrustumPlane, RenderMode, ViewportCamera};
pub use geometry::{
    GizmoMode, GpuVertex, LineVertex, MeshLodSelector, PrimitiveKind, build_aabb_lines,
    build_gizmo_lines, build_grid_lines, build_primitive_mesh, build_wireframe_lines,
    mesh_to_gpu_vertices, ray_aabb_intersect, transform_aabb,
};
pub use materials::{
    MaterialConnection, MaterialGraph, MaterialNode, MaterialNodeKind, MaterialParams, Particle,
    ParticleEmitterConfig, ParticleSystemRuntime,
};
pub use renderer::{AurexGpuRenderer, GpuMeshEntry, RenderStats};

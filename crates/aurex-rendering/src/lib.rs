#![forbid(unsafe_code)]
//! Hardware-accelerated `wgpu` 3D PBR renderer, camera math, procedural geometry, and materials.

pub mod camera;
pub mod geometry;
pub mod materials;
pub mod mesh_cache;
pub mod pbr;
pub mod renderer;
pub mod shadows;
pub mod transform_cache;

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
pub use mesh_cache::{
    DEFAULT_CPU_MESH_CACHE_BYTES, DEFAULT_GPU_MESH_CACHE_BYTES, GpuMeshEntry, MeshCacheStats,
    MeshHandle,
};
pub use pbr::{
    PbrBrdfSample, ToneMapMode, aces_filmic_tonemap, agx_tonemap, apply_tonemap, distribution_ggx,
    env_brdf_approx, evaluate_pbr_brdf, fresnel_schlick_f90, measure_hemispherical_reflectance,
    sanitize_non_neg_rgb, sanitize_scalar, v_smith_ggx_correlated,
};
pub use renderer::{
    AurexGpuRenderer, RenderStats, alpha_blend_color_target_state, compute_normal_matrix,
    evaluate_sky_ray_dir, linear_to_srgb_channel, linear_to_srgb_rgb, linear_to_srgb_rgba,
    opaque_color_target_state, sky_view_projection_inverse, srgb_to_linear_channel,
    srgb_to_linear_rgb, srgb_to_linear_rgba, transform_world_normal,
};
pub use shadows::{
    CascadedShadowSet, DEFAULT_CASCADE_BLEND_FRACTION, DEFAULT_CSM_LAMBDA, MAX_SHADOW_DISTANCE,
    SHADOW_CASCADE_COUNT, SHADOW_MAP_RESOLUTION, ShadowCascade, compute_cascade_splits,
    compute_cascaded_shadow_matrices, stable_shadow_view,
};
pub use transform_cache::{InstanceUploadStats, TransformCacheStats};

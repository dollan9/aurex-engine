#![forbid(unsafe_code)]

use crate::camera::{Frustum, RenderMode, ViewportCamera};
use crate::geometry::{
    GizmoMode, GpuVertex, LineVertex, PrimitiveKind, build_aabb_lines, build_gizmo_lines,
    build_grid_lines, build_primitive_mesh, build_wireframe_lines, transform_aabb,
};
use crate::mesh_cache::{
    BoundedCpuMeshCache, GpuEnsureResult, GpuMeshCache, GpuMeshEntry, MeshCacheStats, MeshHandle,
    MeshSourceKey, align_up,
};
use crate::pbr::sanitize_scalar;
pub use crate::pbr::{ToneMapMode, aces_filmic_tonemap, agx_tonemap, apply_tonemap};
use crate::shadows::{
    DEFAULT_CASCADE_BLEND_FRACTION, SHADOW_CASCADE_COUNT, SHADOW_MAP_RESOLUTION,
    compute_cascaded_shadow_matrices,
};
use crate::transform_cache::{InstanceUploadStats, TransformCacheStats, WorldTransformCache};
use aurex_assets::{AssetDatabase, MeshData};
use aurex_core::{AssetId, EngineError, EngineResult, EntityUuid, ErrorCode, RenderingProfile};
use aurex_ecs::{AurexWorld, DynamicComponents, EntityMeta, PropertyValue, Transform3D};
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat3, Mat4, Vec3, Vec4};
use std::collections::HashSet;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;

const DEFAULT_FRAME_UPLOAD_BUDGET: usize = 64 * 1024 * 1024;

/// Color target state for opaque rendering passes (`BlendState::REPLACE`).
#[must_use]
pub const fn opaque_color_target_state(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState::REPLACE),
        write_mask: wgpu::ColorWrites::ALL,
    }
}

/// Color target state for alpha-blended transparent and overlay passes (`BlendState::ALPHA_BLENDING`).
#[must_use]
pub const fn alpha_blend_color_target_state(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    }
}

/// Convert a single IEC 61966-2-1 sRGB channel `[0.0, 1.0]` to linear light.
#[must_use]
pub fn srgb_to_linear_channel(c: f32) -> f32 {
    if !c.is_finite() || c <= 0.0 {
        0.0
    } else if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Convert a single linear light channel to IEC 61966-2-1 sRGB `[0.0, 1.0]`.
#[must_use]
pub fn linear_to_srgb_channel(c: f32) -> f32 {
    if !c.is_finite() || c <= 0.0 {
        0.0
    } else {
        let clamped = c.min(1.0);
        if clamped <= 0.0031308 {
            clamped * 12.92
        } else {
            1.055 * clamped.powf(1.0 / 2.4) - 0.055
        }
    }
}

/// Convert an sRGB RGB triplet to linear light space.
#[must_use]
pub fn srgb_to_linear_rgb(rgb: [f32; 3]) -> [f32; 3] {
    [
        srgb_to_linear_channel(rgb[0]),
        srgb_to_linear_channel(rgb[1]),
        srgb_to_linear_channel(rgb[2]),
    ]
}

/// Convert a linear RGB triplet to IEC 61966-2-1 sRGB space.
#[must_use]
pub fn linear_to_srgb_rgb(rgb: [f32; 3]) -> [f32; 3] {
    [
        linear_to_srgb_channel(rgb[0]),
        linear_to_srgb_channel(rgb[1]),
        linear_to_srgb_channel(rgb[2]),
    ]
}

/// Convert an sRGB RGBA color to linear RGB while preserving linear alpha.
#[must_use]
pub fn srgb_to_linear_rgba(rgba: [f32; 4]) -> [f32; 4] {
    [
        srgb_to_linear_channel(rgba[0]),
        srgb_to_linear_channel(rgba[1]),
        srgb_to_linear_channel(rgba[2]),
        rgba[3].clamp(0.0, 1.0),
    ]
}

/// Convert a linear RGBA color to sRGB RGB while preserving linear alpha.
#[must_use]
pub fn linear_to_srgb_rgba(rgba: [f32; 4]) -> [f32; 4] {
    [
        linear_to_srgb_channel(rgba[0]),
        linear_to_srgb_channel(rgba[1]),
        linear_to_srgb_channel(rgba[2]),
        rgba[3].clamp(0.0, 1.0),
    ]
}

/// Compute the translation-free inverse view-projection matrix used to reconstruct world-space sky rays.
#[must_use]
pub fn sky_view_projection_inverse(camera: &ViewportCamera, aspect: f32) -> Mat4 {
    let mut rot_view = camera.view_matrix();
    rot_view.w_axis = Vec4::W;
    let sky_vp = camera.projection_matrix(aspect) * rot_view;
    let inv = sky_vp.inverse();
    if inv.is_finite() { inv } else { Mat4::IDENTITY }
}

/// Reconstruct the normalized world-space sky view ray direction for normalized device coordinates `[-1, 1]`.
#[must_use]
pub fn evaluate_sky_ray_dir(inv_view_proj: Mat4, ndc_x: f32, ndc_y: f32) -> Vec3 {
    let near_clip = inv_view_proj * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
    let far_clip = inv_view_proj * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
    let near_w = if near_clip.w.abs() < 1.0e-6 {
        1.0
    } else {
        near_clip.w
    };
    let far_w = if far_clip.w.abs() < 1.0e-6 {
        1.0
    } else {
        far_clip.w
    };
    let ray_vec = (far_clip.truncate() / far_w) - (near_clip.truncate() / near_w);
    if ray_vec.length_squared() > 1.0e-12 {
        ray_vec.normalize()
    } else {
        Vec3::NEG_Z
    }
}

/// Compute the normalized 3x3 normal matrix (cofactor/inverse-transpose with determinant sign)
/// for transforming surface normals under non-uniform, sheared, or mirrored transforms.
///
/// Uses `f64` intermediates and uniform scale normalization to prevent overflow/underflow, and
/// returns a finite fallback matrix without `NaN` on degenerate/singular or non-finite inputs.
#[must_use]
pub fn compute_normal_matrix(model: Mat4) -> Mat3 {
    let c0 = DVec3::new(
        f64::from(model.x_axis.x),
        f64::from(model.x_axis.y),
        f64::from(model.x_axis.z),
    );
    let c1 = DVec3::new(
        f64::from(model.y_axis.x),
        f64::from(model.y_axis.y),
        f64::from(model.y_axis.z),
    );
    let c2 = DVec3::new(
        f64::from(model.z_axis.x),
        f64::from(model.z_axis.y),
        f64::from(model.z_axis.z),
    );
    if !c0.is_finite() || !c1.is_finite() || !c2.is_finite() {
        return Mat3::IDENTITY;
    }

    let max_col = c0.length().max(c1.length()).max(c2.length());
    if !max_col.is_finite() || max_col <= 1.0e-30 {
        return Mat3::IDENTITY;
    }

    let inv_scale = 1.0 / max_col;
    let u0 = c0 * inv_scale;
    let u1 = c1 * inv_scale;
    let u2 = c2 * inv_scale;

    let cof0 = u1.cross(u2);
    let cof1 = u2.cross(u0);
    let cof2 = u0.cross(u1);
    let det = u0.dot(cof0);
    // Keep +1.0 for det == 0.0 so single-axis collapsed planes retain a valid surface normal.
    let det_sign = if det < 0.0 { -1.0 } else { 1.0 };

    let n0 = cof0 * det_sign;
    let n1 = cof1 * det_sign;
    let n2 = cof2 * det_sign;
    let max_cof = n0.length().max(n1.length()).max(n2.length());
    if !max_cof.is_finite() || max_cof <= 1.0e-30 {
        return Mat3::IDENTITY;
    }

    let norm_scale = 1.0 / max_cof;
    let out = Mat3::from_cols(
        (n0 * norm_scale).as_vec3(),
        (n1 * norm_scale).as_vec3(),
        (n2 * norm_scale).as_vec3(),
    );
    if out.is_finite() { out } else { Mat3::IDENTITY }
}

/// Transform and safely normalize a local-space normal using a precomputed normal matrix,
/// returning a finite unit fallback vector if the transformed normal is degenerate.
#[must_use]
pub fn transform_world_normal(normal_matrix: Mat3, local_normal: Vec3) -> Vec3 {
    let fallback = if local_normal.is_finite() && local_normal.length_squared() > 1.0e-20 {
        local_normal.normalize()
    } else {
        Vec3::Y
    };
    if !normal_matrix.is_finite() || !local_normal.is_finite() {
        return fallback;
    }
    let transformed = normal_matrix * local_normal;
    let len_sq = transformed.length_squared();
    if transformed.is_finite() && len_sq > 1.0e-20 {
        transformed / len_sq.sqrt()
    } else {
        fallback
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    light_view_projs: [[[f32; 4]; 4]; SHADOW_CASCADE_COUNT],
    cascade_splits: [f32; 4],
    camera_pos: [f32; 4],
    camera_forward: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    ambient_sky: [f32; 4],
    ambient_ground: [f32; 4],
    fog_color: [f32; 4],
    fog_params: [f32; 4],
    tonemap_params: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
struct ShadowPassUniform {
    light_view_proj: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
struct ObjectInstance {
    model: [[f32; 4]; 4],
    albedo: [f32; 4],
    pbr_params: [f32; 4],
    normal_matrix: [[f32; 3]; 3],
}

impl ObjectInstance {
    const ATTRS: [wgpu::VertexAttribute; 9] = [
        wgpu::VertexAttribute {
            offset: 0,
            shader_location: 3,
            format: wgpu::VertexFormat::Float32x4,
        },
        wgpu::VertexAttribute {
            offset: 16,
            shader_location: 4,
            format: wgpu::VertexFormat::Float32x4,
        },
        wgpu::VertexAttribute {
            offset: 32,
            shader_location: 5,
            format: wgpu::VertexFormat::Float32x4,
        },
        wgpu::VertexAttribute {
            offset: 48,
            shader_location: 6,
            format: wgpu::VertexFormat::Float32x4,
        },
        wgpu::VertexAttribute {
            offset: 64,
            shader_location: 7,
            format: wgpu::VertexFormat::Float32x4,
        },
        wgpu::VertexAttribute {
            offset: 80,
            shader_location: 8,
            format: wgpu::VertexFormat::Float32x4,
        },
        wgpu::VertexAttribute {
            offset: 96,
            shader_location: 9,
            format: wgpu::VertexFormat::Float32x3,
        },
        wgpu::VertexAttribute {
            offset: 108,
            shader_location: 10,
            format: wgpu::VertexFormat::Float32x3,
        },
        wgpu::VertexAttribute {
            offset: 120,
            shader_location: 11,
            format: wgpu::VertexFormat::Float32x3,
        },
    ];

    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRS,
        }
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
struct SkyUniform {
    inv_view_proj: [[f32; 4]; 4],
    zenith_color: [f32; 4],
    horizon_color: [f32; 4],
    ground_color: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    sky_params: [f32; 4],
    tonemap_params: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
struct LineCameraUniform {
    view_proj: [[f32; 4]; 4],
    color_params: [f32; 4],
}

/// Per-frame rendering telemetry reported to the editor and tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderStats {
    pub draw_calls: u32,
    pub triangles: u32,
    pub uploaded_bytes: usize,
    pub culled_objects: u32,
    pub instanced_batches: u32,
    pub instances_drawn: u32,
}

struct DrawCommand {
    mesh: MeshHandle,
    instance: ObjectInstance,
    distance_sq: f32,
}

struct CachedTextureTarget {
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

struct CachedOffscreenColor {
    width: u32,
    height: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

/// Hardware-accelerated `wgpu` 3D PBR renderer with headless offscreen PNG readback and editor sharing.
pub struct AurexGpuRenderer {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    target_format: wgpu::TextureFormat,
    pub rendering_profile: RenderingProfile,
    tone_map_mode: ToneMapMode,
    exposure: f32,

    pbr_pipeline: wgpu::RenderPipeline,
    pbr_transparent_pipeline: wgpu::RenderPipeline,
    pbr_wireframe_pipeline: Option<wgpu::RenderPipeline>,
    shadow_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    lines_pipeline: wgpu::RenderPipeline,

    camera_uniform_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    shadow_uniform_buffers: [wgpu::Buffer; SHADOW_CASCADE_COUNT],
    shadow_bind_groups: [wgpu::BindGroup; SHADOW_CASCADE_COUNT],
    shadow_layer_views: [wgpu::TextureView; SHADOW_CASCADE_COUNT],

    instance_buffer: wgpu::Buffer,
    instance_capacity: usize,
    instance_staging: Vec<ObjectInstance>,
    last_uploaded_instance_bytes: Vec<u8>,
    instance_upload_stats: InstanceUploadStats,
    draw_cmds: Vec<DrawCommand>,
    transparent_draw_cmds: Vec<DrawCommand>,
    draw_batches: Vec<(MeshHandle, u32, u32)>,
    transparent_draw_batches: Vec<(MeshHandle, u32, u32)>,
    selected_set: HashSet<EntityUuid>,
    line_staging: Vec<LineVertex>,

    sky_uniform_buffer: wgpu::Buffer,
    sky_bind_group: wgpu::BindGroup,

    line_camera_uniform_buffer: wgpu::Buffer,
    line_camera_bind_group: wgpu::BindGroup,
    line_vertex_buffer: Option<(wgpu::Buffer, usize)>,

    depth_target: Option<CachedTextureTarget>,
    offscreen_color: Option<CachedOffscreenColor>,

    mesh_cache: GpuMeshCache,
    cpu_mesh_cache: BoundedCpuMeshCache,
    transform_cache: WorldTransformCache,
    frame_uploaded_bytes: usize,
}

impl AurexGpuRenderer {
    /// Initialize a standalone headless `wgpu` device/queue targeting `Rgba8Unorm`.
    pub fn new_headless() -> EngineResult<Self> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .map_err(|e| {
            EngineError::new(
                ErrorCode::RenderFailure,
                format!("No compatible wgpu adapter found: {e}"),
            )
        })?;

        let required_features = if adapter
            .features()
            .contains(wgpu::Features::POLYGON_MODE_LINE)
        {
            wgpu::Features::POLYGON_MODE_LINE
        } else {
            wgpu::Features::empty()
        };

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features,
            ..Default::default()
        }))
        .map_err(|e| {
            EngineError::new(
                ErrorCode::RenderFailure,
                format!("Failed to create wgpu device: {e}"),
            )
        })?;

        Self::from_device(
            Arc::new(device),
            Arc::new(queue),
            wgpu::TextureFormat::Rgba8Unorm,
        )
    }

    /// Construct a renderer sharing an existing `wgpu::Device` and `wgpu::Queue` (e.g. from `aurex-editor`).
    pub fn from_device(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        target_format: wgpu::TextureFormat,
    ) -> EngineResult<Self> {
        let pbr_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurex_pbr_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/pbr.wgsl").into()),
        });
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurex_shadow_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/shadow.wgsl").into()),
        });
        let lines_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurex_lines_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/lines.wgsl").into()),
        });
        let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurex_sky_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/sky.wgsl").into()),
        });

        let camera_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aurex_camera_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<CameraUniform>() as u64
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });

        let shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aurex_shadow_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(
                        std::mem::size_of::<ShadowPassUniform>() as u64
                    ),
                },
                count: None,
            }],
        });

        let sky_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aurex_sky_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(std::mem::size_of::<SkyUniform>() as u64),
                },
                count: None,
            }],
        });

        let line_camera_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aurex_line_camera_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(
                        std::mem::size_of::<LineCameraUniform>() as u64
                    ),
                },
                count: None,
            }],
        });

        let pbr_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aurex_pbr_pipeline_layout"),
            bind_group_layouts: &[Some(&camera_bgl)],
            immediate_size: 0,
        });

        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aurex_shadow_pipeline_layout"),
            bind_group_layouts: &[Some(&shadow_bgl)],
            immediate_size: 0,
        });

        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aurex_sky_pipeline_layout"),
            bind_group_layouts: &[Some(&sky_bgl)],
            immediate_size: 0,
        });

        let lines_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aurex_lines_pipeline_layout"),
            bind_group_layouts: &[Some(&line_camera_bgl)],
            immediate_size: 0,
        });

        let opaque_color_target = [Some(opaque_color_target_state(target_format))];
        let alpha_blend_color_target = [Some(alpha_blend_color_target_state(target_format))];

        let pbr_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("aurex_pbr_pipeline"),
            layout: Some(&pbr_layout),
            vertex: wgpu::VertexState {
                module: &pbr_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(GpuVertex::layout()), Some(ObjectInstance::layout())],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &pbr_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &opaque_color_target,
            }),
            multiview_mask: None,
            cache: None,
        });

        let pbr_transparent_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("aurex_pbr_transparent_pipeline"),
                layout: Some(&pbr_layout),
                vertex: wgpu::VertexState {
                    module: &pbr_shader,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(GpuVertex::layout()), Some(ObjectInstance::layout())],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: Some(wgpu::Face::Back),
                    unclipped_depth: false,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &pbr_shader,
                    entry_point: Some("fs_main_transparent"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &alpha_blend_color_target,
                }),
                multiview_mask: None,
                cache: None,
            });

        let pbr_wireframe_pipeline = if device
            .features()
            .contains(wgpu::Features::POLYGON_MODE_LINE)
        {
            Some(
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("aurex_pbr_wireframe_pipeline"),
                    layout: Some(&pbr_layout),
                    vertex: wgpu::VertexState {
                        module: &pbr_shader,
                        entry_point: Some("vs_main"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers: &[Some(GpuVertex::layout()), Some(ObjectInstance::layout())],
                    },
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        strip_index_format: None,
                        front_face: wgpu::FrontFace::Ccw,
                        cull_mode: None,
                        unclipped_depth: false,
                        polygon_mode: wgpu::PolygonMode::Line,
                        conservative: false,
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::LessEqual),
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &pbr_shader,
                        entry_point: Some("fs_main"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &opaque_color_target,
                    }),
                    multiview_mask: None,
                    cache: None,
                }),
            )
        } else {
            None
        };

        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("aurex_shadow_pipeline"),
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vs_shadow"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(GpuVertex::layout()), Some(ObjectInstance::layout())],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.2,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });

        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("aurex_sky_pipeline"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState {
                module: &sky_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &sky_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &opaque_color_target,
            }),
            multiview_mask: None,
            cache: None,
        });

        let lines_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("aurex_lines_pipeline"),
            layout: Some(&lines_layout),
            vertex: wgpu::VertexState {
                module: &lines_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(LineVertex::layout())],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &lines_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &alpha_blend_color_target,
            }),
            multiview_mask: None,
            cache: None,
        });

        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aurex_shadow_csm_array"),
            size: wgpu::Extent3d {
                width: SHADOW_MAP_RESOLUTION,
                height: SHADOW_MAP_RESOLUTION,
                depth_or_array_layers: SHADOW_CASCADE_COUNT as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_array_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("aurex_shadow_csm_array_view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let shadow_layer_views: [wgpu::TextureView; SHADOW_CASCADE_COUNT] =
            std::array::from_fn(|layer| {
                shadow_texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("aurex_shadow_cascade_layer_view"),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer as u32,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            });
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("aurex_shadow_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        let camera_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aurex_camera_uniform"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aurex_camera_bg"),
            layout: &camera_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shadow_array_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
        });
        let shadow_uniform_buffers: [wgpu::Buffer; SHADOW_CASCADE_COUNT] =
            std::array::from_fn(|_| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("aurex_shadow_cascade_uniform"),
                    size: std::mem::size_of::<ShadowPassUniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            });
        let shadow_bind_groups: [wgpu::BindGroup; SHADOW_CASCADE_COUNT] =
            std::array::from_fn(|idx| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("aurex_shadow_cascade_bg"),
                    layout: &shadow_bgl,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: shadow_uniform_buffers[idx].as_entire_binding(),
                    }],
                })
            });

        let instance_capacity = 256_usize;
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aurex_instance_vb"),
            size: (instance_capacity * std::mem::size_of::<ObjectInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let sky_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aurex_sky_uniform"),
            size: std::mem::size_of::<SkyUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aurex_sky_bg"),
            layout: &sky_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: sky_uniform_buffer.as_entire_binding(),
            }],
        });

        let line_camera_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aurex_line_camera_uniform"),
            size: std::mem::size_of::<LineCameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let line_camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aurex_line_camera_bg"),
            layout: &line_camera_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: line_camera_uniform_buffer.as_entire_binding(),
            }],
        });

        Ok(Self {
            device,
            queue,
            target_format,
            rendering_profile: RenderingProfile::Balanced,
            tone_map_mode: ToneMapMode::AgX,
            exposure: 1.0,
            pbr_pipeline,
            pbr_transparent_pipeline,
            pbr_wireframe_pipeline,
            shadow_pipeline,
            sky_pipeline,
            lines_pipeline,
            camera_uniform_buffer,
            camera_bind_group,
            shadow_uniform_buffers,
            shadow_bind_groups,
            shadow_layer_views,
            instance_buffer,
            instance_capacity,
            instance_staging: Vec::with_capacity(instance_capacity),
            last_uploaded_instance_bytes: Vec::with_capacity(
                instance_capacity * std::mem::size_of::<ObjectInstance>(),
            ),
            instance_upload_stats: InstanceUploadStats::default(),
            draw_cmds: Vec::with_capacity(instance_capacity),
            transparent_draw_cmds: Vec::with_capacity(32),
            draw_batches: Vec::with_capacity(32),
            transparent_draw_batches: Vec::with_capacity(16),
            selected_set: HashSet::with_capacity(32),
            line_staging: Vec::with_capacity(512),
            sky_uniform_buffer,
            sky_bind_group,
            line_camera_uniform_buffer,
            line_camera_bind_group,
            line_vertex_buffer: None,
            depth_target: None,
            offscreen_color: None,
            mesh_cache: GpuMeshCache::default(),
            cpu_mesh_cache: BoundedCpuMeshCache::default(),
            transform_cache: WorldTransformCache::default(),
            frame_uploaded_bytes: 0,
        })
    }

    /// Borrow the underlying `wgpu::Device`.
    #[must_use]
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Borrow the underlying `wgpu::Queue`.
    #[must_use]
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Target texture format this renderer's pipelines were compiled against.
    #[must_use]
    pub fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Active HDR tone-mapping operator (`AgX` by default).
    #[must_use]
    pub fn tone_map_mode(&self) -> ToneMapMode {
        self.tone_map_mode
    }

    /// Select the active HDR tone-mapping operator (`AgX` or `AcesFilmic`) for sky and PBR passes.
    pub fn set_tone_map_mode(&mut self, mode: ToneMapMode) {
        self.tone_map_mode = mode;
    }

    /// Active linear pre-tonemap exposure multiplier (`1.0` by default).
    #[must_use]
    pub fn exposure(&self) -> f32 {
        self.exposure
    }

    /// Set the linear pre-tonemap exposure multiplier, sanitized into `[0.0, 64.0]`.
    pub fn set_exposure(&mut self, exposure: f32) {
        self.exposure = sanitize_scalar(exposure, 0.0, 64.0, 1.0);
    }

    /// Reset per-frame streaming upload accounting.
    pub fn reset_frame_upload_budget(&mut self) {
        self.frame_uploaded_bytes = 0;
    }

    /// Ensure a mesh is uploaded (or deduplicated) in GPU buffers under `frame_upload_budget`.
    pub fn ensure_mesh(&mut self, key: &str, mesh: &MeshData, frame_upload_budget: usize) -> bool {
        self.ensure_mesh_handle(key, mesh, frame_upload_budget)
            .is_some()
    }

    /// Intern `key` and ensure its mesh is resident in GPU buffers, returning its typed `MeshHandle`.
    pub fn ensure_mesh_handle(
        &mut self,
        key: &str,
        mesh: &MeshData,
        frame_upload_budget: usize,
    ) -> Option<MeshHandle> {
        let handle = self.mesh_cache.intern_str(key)?;
        self.upload_for_handle(handle, key, mesh, frame_upload_budget)
            .then_some(handle)
    }

    /// Ensure a built-in primitive mesh is resident in GPU buffers without string key allocations.
    pub fn ensure_primitive_mesh(
        &mut self,
        kind: PrimitiveKind,
        frame_upload_budget: usize,
    ) -> Option<MeshHandle> {
        if let Some(handle) = self.mesh_cache.get_resident_primitive_and_touch(kind) {
            return Some(handle);
        }
        let handle = self.mesh_cache.intern_primitive(kind)?;
        let mesh = build_primitive_mesh(kind);
        self.upload_for_handle(handle, kind.cache_key(), &mesh, frame_upload_budget)
            .then_some(handle)
    }

    /// Ensure an `AssetId` mesh payload is resident in GPU buffers without string key allocations.
    pub fn ensure_asset_mesh(
        &mut self,
        asset_id: AssetId,
        mesh: &MeshData,
        frame_upload_budget: usize,
    ) -> Option<MeshHandle> {
        let handle = self.mesh_cache.intern_asset(asset_id)?;
        let label = format!("asset:{asset_id}");
        self.upload_for_handle(handle, &label, mesh, frame_upload_budget)
            .then_some(handle)
    }

    /// Look up the typed `MeshHandle` for a previously interned key without allocating.
    #[must_use]
    pub fn mesh_handle_for_key(&self, key: &str) -> Option<MeshHandle> {
        self.mesh_cache.lookup_str(key)
    }

    /// Return whether `handle` currently has resident GPU buffers.
    #[must_use]
    pub fn is_gpu_mesh_resident(&self, handle: MeshHandle) -> bool {
        self.mesh_cache.is_resident(handle)
    }

    /// Borrow the resident `GpuMeshEntry` for `handle`, if present in VRAM.
    #[must_use]
    pub fn gpu_mesh_entry(&self, handle: MeshHandle) -> Option<&GpuMeshEntry> {
        self.mesh_cache.get(handle)
    }

    /// Set the GPU mesh cache VRAM byte budget and immediately evict excess LRU entries.
    pub fn set_gpu_mesh_cache_budget(&mut self, max_bytes: usize) -> usize {
        self.mesh_cache.set_max_bytes(max_bytes)
    }

    /// Evict least-recently-used GPU meshes until VRAM usage fits within the configured budget.
    pub fn evict_gpu_meshes_over_budget(&mut self) -> usize {
        self.mesh_cache.evict_over_budget(None)
    }

    /// Set the bounded CPU wireframe fallback cache byte budget and evict excess LRU entries.
    pub fn set_cpu_mesh_cache_budget(&mut self, max_bytes: usize) -> usize {
        self.cpu_mesh_cache.set_max_bytes(max_bytes)
    }

    /// Release all entries in the bounded CPU wireframe fallback cache.
    pub fn clear_cpu_mesh_cache(&mut self) {
        self.cpu_mesh_cache.clear();
    }

    /// Snapshot current residency, deduplication, and eviction statistics for GPU and CPU mesh caches.
    #[must_use]
    pub fn mesh_cache_stats(&self) -> MeshCacheStats {
        MeshCacheStats {
            gpu_mesh_count: self.mesh_cache.resident_count(),
            gpu_unique_buffer_count: self.mesh_cache.unique_buffer_count(),
            gpu_vram_bytes: self.mesh_cache.vram_bytes(),
            gpu_budget_bytes: self.mesh_cache.max_bytes(),
            gpu_evictions: self.mesh_cache.evictions(),
            deduplicated_uploads: self.mesh_cache.deduplicated_uploads(),
            cpu_mesh_count: self.cpu_mesh_cache.count(),
            cpu_ram_bytes: self.cpu_mesh_cache.ram_bytes(),
            cpu_budget_bytes: self.cpu_mesh_cache.max_bytes(),
            cpu_evictions: self.cpu_mesh_cache.evictions(),
            hardware_wireframe_pipeline: self.pbr_wireframe_pipeline.is_some(),
        }
    }

    /// Snapshot cumulative world-transform hierarchy and normal-matrix cache statistics.
    #[must_use]
    pub fn transform_cache_stats(&self) -> TransformCacheStats {
        self.transform_cache.stats()
    }

    /// Snapshot cumulative instance-buffer upload and unchanged-upload skip statistics.
    #[must_use]
    pub fn instance_upload_stats(&self) -> InstanceUploadStats {
        self.instance_upload_stats
    }

    fn upload_for_handle(
        &mut self,
        handle: MeshHandle,
        label: &str,
        mesh: &MeshData,
        frame_upload_budget: usize,
    ) -> bool {
        let remaining = frame_upload_budget.saturating_sub(self.frame_uploaded_bytes);
        match self.mesh_cache.ensure_resident(
            handle,
            label,
            mesh,
            remaining,
            &self.device,
            &self.queue,
        ) {
            GpuEnsureResult::Hit => true,
            GpuEnsureResult::Uploaded(bytes) => {
                self.frame_uploaded_bytes = self.frame_uploaded_bytes.saturating_add(bytes);
                true
            }
            GpuEnsureResult::SkippedBudgetOrEmpty => false,
        }
    }

    /// Render the active `AurexWorld` into an existing `wgpu::TextureView` (e.g. an `egui` viewport).
    #[allow(clippy::too_many_arguments)]
    pub fn render_world_to_target(
        &mut self,
        world: &AurexWorld,
        asset_db: Option<&AssetDatabase>,
        camera: &ViewportCamera,
        render_mode: RenderMode,
        selected: &[EntityUuid],
        gizmo_mode: Option<&str>,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> EngineResult<RenderStats> {
        if width == 0 || height == 0 {
            return Err(EngineError::invalid_input(
                "Render target dimensions must be greater than zero",
            ));
        }

        self.frame_uploaded_bytes = 0;
        self.mesh_cache.begin_frame();
        self.transform_cache.begin_frame();
        self.ensure_depth_target(width, height);

        let aspect = width as f32 / height as f32;
        let view_proj = camera.view_proj(aspect);
        let frustum = Frustum::from_view_proj(view_proj);

        let (sun_dir, sun_color) = extract_directional_light(world);
        let unlit_flag = if render_mode == RenderMode::Unlit {
            1.0
        } else {
            0.0
        };
        let wireframe_flag = if render_mode == RenderMode::Wireframe {
            1.0
        } else {
            0.0
        };

        let cam_pos = camera.effective_position();
        let cam_fwd = camera.forward();
        let csm = compute_cascaded_shadow_matrices(camera, aspect, sun_dir, SHADOW_MAP_RESOLUTION);
        let light_view_projs: [[[f32; 4]; 4]; SHADOW_CASCADE_COUNT] =
            std::array::from_fn(|i| csm.cascades[i].light_view_proj.to_cols_array_2d());

        let output_srgb_flag = if self.target_format.is_srgb() {
            0.0
        } else {
            1.0
        };

        let tonemap_params = [
            self.tone_map_mode.shader_id(),
            sanitize_scalar(self.exposure, 0.0, 64.0, 1.0),
            0.0,
            0.0,
        ];

        let cam_uniform = CameraUniform {
            view_proj: view_proj.to_cols_array_2d(),
            light_view_projs,
            cascade_splits: [
                csm.split_distances[0],
                csm.split_distances[1],
                csm.split_distances[2],
                DEFAULT_CASCADE_BLEND_FRACTION,
            ],
            camera_pos: [cam_pos.x, cam_pos.y, cam_pos.z, output_srgb_flag],
            camera_forward: [
                cam_fwd.x,
                cam_fwd.y,
                cam_fwd.z,
                1.0 / (SHADOW_MAP_RESOLUTION as f32),
            ],
            sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, 0.0],
            sun_color,
            ambient_sky: [0.42, 0.52, 0.74, 1.0],
            ambient_ground: [0.15, 0.16, 0.20, 1.0],
            fog_color: [0.105, 0.132, 0.185, 1.0],
            fog_params: [0.030, 13.0, unlit_flag, wireframe_flag],
            tonemap_params,
        };
        self.queue.write_buffer(
            &self.camera_uniform_buffer,
            0,
            bytemuck::bytes_of(&cam_uniform),
        );
        for (idx, buf) in self.shadow_uniform_buffers.iter().enumerate() {
            let shadow_uniform = ShadowPassUniform {
                light_view_proj: light_view_projs[idx],
            };
            self.queue
                .write_buffer(buf, 0, bytemuck::bytes_of(&shadow_uniform));
        }

        let sky_inv_vp = sky_view_projection_inverse(camera, aspect);
        let sky_uniform = SkyUniform {
            inv_view_proj: sky_inv_vp.to_cols_array_2d(),
            zenith_color: [0.024, 0.036, 0.068, 1.0],
            horizon_color: [0.105, 0.132, 0.185, 1.0],
            ground_color: [0.020, 0.023, 0.030, 1.0],
            sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, 0.0],
            sun_color,
            sky_params: [output_srgb_flag, 0.18, 0.06, 1.0],
            tonemap_params,
        };
        self.queue.write_buffer(
            &self.sky_uniform_buffer,
            0,
            bytemuck::bytes_of(&sky_uniform),
        );

        let line_cam = LineCameraUniform {
            view_proj: view_proj.to_cols_array_2d(),
            color_params: [output_srgb_flag, 0.0, 0.0, 0.0],
        };
        self.queue.write_buffer(
            &self.line_camera_uniform_buffer,
            0,
            bytemuck::bytes_of(&line_cam),
        );

        self.draw_cmds.clear();
        self.transparent_draw_cmds.clear();
        self.selected_set.clear();
        self.selected_set.extend(selected.iter().copied());
        self.line_staging.clear();
        self.line_staging.extend(build_grid_lines(16, 1.0, 4));
        let mut culled_objects = 0_u32;
        let mut gizmo_origin: Option<[f32; 3]> = None;

        for entity_ref in world.world.iter_entities() {
            let Some(meta) = entity_ref.get::<EntityMeta>() else {
                continue;
            };
            if !meta.enabled {
                continue;
            }
            let model = self.transform_cache.resolve_world_model(world, meta.uuid);
            let is_selected = self.selected_set.contains(&meta.uuid);
            if is_selected && gizmo_origin.is_none() {
                let pos = model.transform_point3(Vec3::ZERO);
                gizmo_origin = Some(pos.to_array());
            }

            let Some(dyn_comps) = entity_ref.get::<DynamicComponents>() else {
                continue;
            };

            if render_mode == RenderMode::CollisionView
                && let Some(col_comp) = dyn_comps.get("aurex.collider")
                && col_comp.enabled
            {
                let half = match col_comp.fields.get("half_extents") {
                    Some(PropertyValue::Vec3(v)) => *v,
                    _ => [0.5, 0.5, 0.5],
                };
                let is_trigger = matches!(
                    col_comp.fields.get("is_trigger"),
                    Some(PropertyValue::Bool(true))
                );
                let col_color = if is_trigger {
                    [0.98, 0.78, 0.18, 1.0]
                } else {
                    [0.22, 0.95, 0.38, 1.0]
                };
                let (wmin, wmax) = transform_aabb([-half[0], -half[1], -half[2]], half, model);
                self.line_staging
                    .extend(build_aabb_lines(wmin, wmax, col_color));
            }

            let Some(mesh_comp) = dyn_comps.get("aurex.mesh_renderer") else {
                continue;
            };
            if !mesh_comp.enabled {
                continue;
            }

            let has_asset_ref = matches!(
                mesh_comp.fields.get("mesh_asset"),
                Some(PropertyValue::AssetRef(Some(_)))
            );
            if !has_asset_ref {
                let prim_name = match mesh_comp.fields.get("primitive") {
                    Some(PropertyValue::Enum { selected, .. }) => selected.as_str(),
                    Some(PropertyValue::String(s)) => s.as_str(),
                    _ => "cube",
                };
                if let Some(kind) = PrimitiveKind::from_name(prim_name) {
                    let (local_min, local_max) = kind.local_bounds();
                    let (world_min, world_max) = transform_aabb(local_min, local_max, model);
                    if !frustum.intersects_aabb(world_min, world_max)
                        || is_small_detail_culled(
                            self.rendering_profile,
                            world_min,
                            world_max,
                            cam_pos,
                        )
                    {
                        culled_objects = culled_objects.saturating_add(1);
                        continue;
                    }
                }
            }

            let Some(mesh_handle) = self.resolve_entity_mesh(mesh_comp, asset_db) else {
                continue;
            };
            let Some(entry) = self.mesh_cache.get(mesh_handle) else {
                continue;
            };

            let (world_min, world_max) =
                transform_aabb(entry.bounding_min, entry.bounding_max, model);

            if !frustum.intersects_aabb(world_min, world_max)
                || is_small_detail_culled(self.rendering_profile, world_min, world_max, cam_pos)
            {
                culled_objects = culled_objects.saturating_add(1);
                continue;
            }

            if is_selected {
                self.line_staging.extend(build_aabb_lines(
                    world_min,
                    world_max,
                    [0.98, 0.68, 0.15, 1.0],
                ));
            }

            if render_mode == RenderMode::NavigationView {
                self.line_staging.extend(build_aabb_lines(
                    world_min,
                    world_max,
                    [0.18, 0.88, 0.96, 0.95],
                ));
            }

            if render_mode == RenderMode::Wireframe && self.pbr_wireframe_pipeline.is_none() {
                if let Some(cpu_mesh) = self.resolve_wireframe_cpu_mesh(mesh_handle, asset_db) {
                    let wire_col = if is_selected {
                        [0.98, 0.72, 0.22, 1.0]
                    } else {
                        [0.82, 0.90, 0.98, 1.0]
                    };
                    self.line_staging
                        .extend(build_wireframe_lines(&cpu_mesh, model, wire_col));
                }
                continue;
            }

            let albedo = match mesh_comp.fields.get("albedo") {
                Some(PropertyValue::ColorRgba(c)) => [
                    sanitize_scalar(c[0], 0.0, 1.0, 0.78),
                    sanitize_scalar(c[1], 0.0, 1.0, 0.80),
                    sanitize_scalar(c[2], 0.0, 1.0, 0.84),
                    sanitize_scalar(c[3], 0.0, 1.0, 1.0),
                ],
                _ => [0.78, 0.80, 0.84, 1.0],
            };
            let metallic = match mesh_comp.fields.get("metallic") {
                Some(PropertyValue::Float(v)) => sanitize_scalar(*v as f32, 0.0, 1.0, 0.1),
                _ => 0.1,
            };
            let roughness = match mesh_comp.fields.get("roughness") {
                Some(PropertyValue::Float(v)) => sanitize_scalar(*v as f32, 0.05, 1.0, 0.55),
                _ => 0.55,
            };
            let emissive = match mesh_comp.fields.get("emissive") {
                Some(PropertyValue::Float(v)) => sanitize_scalar(*v as f32, 0.0, 1.0e4, 0.0),
                _ => 0.0,
            };
            let is_transparent = render_mode != RenderMode::Wireframe
                && match mesh_comp.fields.get("alpha_mode") {
                    Some(PropertyValue::Enum { selected, .. }) => {
                        selected.eq_ignore_ascii_case("blend")
                            || selected.eq_ignore_ascii_case("transparent")
                    }
                    Some(PropertyValue::String(s)) => {
                        s.eq_ignore_ascii_case("blend") || s.eq_ignore_ascii_case("transparent")
                    }
                    _ => false,
                };
            let obj_center = Vec3::from_array([
                (world_min[0] + world_max[0]) * 0.5,
                (world_min[1] + world_max[1]) * 0.5,
                (world_min[2] + world_max[2]) * 0.5,
            ]);
            let distance_sq = (obj_center - cam_pos).length_squared();

            let normal_matrix = self
                .transform_cache
                .get_or_compute_normal_matrix(meta.uuid, |m| {
                    compute_normal_matrix(m).to_cols_array_2d()
                });
            let cmd = DrawCommand {
                mesh: mesh_handle,
                instance: ObjectInstance {
                    model: model.to_cols_array_2d(),
                    albedo,
                    pbr_params: [
                        metallic,
                        roughness,
                        emissive,
                        if is_selected { 1.0 } else { 0.0 },
                    ],
                    normal_matrix,
                },
                distance_sq,
            };
            if is_transparent {
                self.transparent_draw_cmds.push(cmd);
            } else {
                self.draw_cmds.push(cmd);
            }
        }
        self.transform_cache.end_frame(world);

        if let Some(mode_str) = gizmo_mode
            && let Some(mode) = GizmoMode::parse(mode_str)
            && let Some(origin) = gizmo_origin
        {
            let dist = (cam_pos - Vec3::from_array(origin)).length().max(1.0);
            let gizmo_scale = (dist * 0.18).clamp(0.6, 8.0);
            self.line_staging
                .extend(build_gizmo_lines(origin, mode, gizmo_scale));
        }

        self.instance_staging.clear();
        self.draw_batches.clear();
        self.transparent_draw_batches.clear();
        let total_instances = self.draw_cmds.len() + self.transparent_draw_cmds.len();
        if total_instances > 0 {
            self.ensure_instance_capacity(total_instances);
        }
        if !self.draw_cmds.is_empty() {
            self.draw_cmds.sort_unstable_by_key(|cmd| cmd.mesh);

            let mut run_handle = self.draw_cmds[0].mesh;
            let mut run_start = 0_u32;
            for (idx, cmd) in self.draw_cmds.iter().enumerate() {
                if cmd.mesh != run_handle {
                    let end = idx as u32;
                    self.draw_batches.push((run_handle, run_start, end));
                    run_handle = cmd.mesh;
                    run_start = end;
                }
                self.instance_staging.push(cmd.instance);
            }
            let total_opaque = self.draw_cmds.len() as u32;
            self.draw_batches
                .push((run_handle, run_start, total_opaque));
        }
        if !self.transparent_draw_cmds.is_empty() {
            self.transparent_draw_cmds
                .sort_by(|a, b| b.distance_sq.total_cmp(&a.distance_sq));
            let base_offset = self.instance_staging.len() as u32;
            let mut run_handle = self.transparent_draw_cmds[0].mesh;
            let mut run_start = base_offset;
            for (idx, cmd) in self.transparent_draw_cmds.iter().enumerate() {
                let abs_idx = base_offset + (idx as u32);
                if cmd.mesh != run_handle {
                    self.transparent_draw_batches
                        .push((run_handle, run_start, abs_idx));
                    run_handle = cmd.mesh;
                    run_start = abs_idx;
                }
                self.instance_staging.push(cmd.instance);
            }
            let end_offset = self.instance_staging.len() as u32;
            self.transparent_draw_batches
                .push((run_handle, run_start, end_offset));
        }
        if !self.instance_staging.is_empty() {
            let staging_bytes = bytemuck::cast_slice::<ObjectInstance, u8>(&self.instance_staging);
            if self.last_uploaded_instance_bytes.as_slice() != staging_bytes {
                self.queue
                    .write_buffer(&self.instance_buffer, 0, staging_bytes);
                self.last_uploaded_instance_bytes.clear();
                self.last_uploaded_instance_bytes
                    .extend_from_slice(staging_bytes);
                self.instance_upload_stats.total_uploads =
                    self.instance_upload_stats.total_uploads.saturating_add(1);
                self.instance_upload_stats.last_uploaded_bytes = staging_bytes.len();
            } else {
                self.instance_upload_stats.skipped_unchanged_uploads = self
                    .instance_upload_stats
                    .skipped_unchanged_uploads
                    .saturating_add(1);
                self.instance_upload_stats.last_uploaded_bytes = 0;
            }
            self.instance_upload_stats.last_instance_count = self.instance_staging.len();
        } else {
            self.instance_upload_stats.last_instance_count = 0;
            self.instance_upload_stats.last_uploaded_bytes = 0;
        }

        let line_count = self.line_staging.len() as u32;
        if !self.line_staging.is_empty() {
            let needed = self.line_staging.len() * std::mem::size_of::<LineVertex>();
            self.ensure_line_vertex_capacity(needed);
            if let Some((buf, _)) = &self.line_vertex_buffer {
                self.queue.write_buffer(
                    buf,
                    0,
                    bytemuck::cast_slice::<LineVertex, u8>(&self.line_staging),
                );
            }
        }

        let Some(depth) = &self.depth_target else {
            return Err(EngineError::new(
                ErrorCode::RenderFailure,
                "Depth target was not initialized",
            ));
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aurex_render_encoder"),
            });

        let mut stats = RenderStats {
            draw_calls: 0,
            triangles: 0,
            uploaded_bytes: self.frame_uploaded_bytes,
            culled_objects,
            instanced_batches: 0,
            instances_drawn: 0,
        };

        // 0. Hardware 3-Cascade 2048x2048 Directional Shadow Map Passes
        if !self.draw_batches.is_empty() && render_mode == RenderMode::Lit {
            for cascade_idx in 0..SHADOW_CASCADE_COUNT {
                let mut spass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("aurex_shadow_cascade_pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.shadow_layer_views[cascade_idx],
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                spass.set_pipeline(&self.shadow_pipeline);
                spass.set_bind_group(0, &self.shadow_bind_groups[cascade_idx], &[]);
                spass.set_vertex_buffer(1, self.instance_buffer.slice(..));
                for (mesh_handle, start, end) in &self.draw_batches {
                    let Some(entry) = self.mesh_cache.get(*mesh_handle) else {
                        continue;
                    };
                    spass.set_vertex_buffer(0, entry.vertex_buffer.slice(..));
                    spass.set_index_buffer(entry.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    spass.draw_indexed(0..entry.index_count, 0, *start..*end);
                }
            }
        }

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aurex_main_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.08,
                            g: 0.10,
                            b: 0.14,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            // 1. Instanced opaque PBR meshes (or hardware PolygonMode::Line wireframe when supported)
            if !self.draw_batches.is_empty() {
                let active_pipeline = match (render_mode, &self.pbr_wireframe_pipeline) {
                    (RenderMode::Wireframe, Some(wire_pipeline)) => wire_pipeline,
                    _ => &self.pbr_pipeline,
                };
                pass.set_pipeline(active_pipeline);
                pass.set_bind_group(0, &self.camera_bind_group, &[]);
                pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
                for (mesh_handle, start, end) in &self.draw_batches {
                    let Some(entry) = self.mesh_cache.get(*mesh_handle) else {
                        continue;
                    };
                    let instance_count = end.saturating_sub(*start);
                    pass.set_vertex_buffer(0, entry.vertex_buffer.slice(..));
                    pass.set_index_buffer(entry.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..entry.index_count, 0, *start..*end);
                    stats.draw_calls = stats.draw_calls.saturating_add(1);
                    stats.instanced_batches = stats.instanced_batches.saturating_add(1);
                    stats.instances_drawn = stats.instances_drawn.saturating_add(instance_count);
                    stats.triangles = stats
                        .triangles
                        .saturating_add((entry.index_count / 3).saturating_mul(instance_count));
                }
            }

            // 2. Sky dome backdrop (drawn after opaque geometry at z = 0.9999 so occluded sky pixels are rejected by Early-Z)
            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(0, &self.sky_bind_group, &[]);
            pass.draw(0..3, 0..1);
            stats.draw_calls = stats.draw_calls.saturating_add(1);
            stats.triangles = stats.triangles.saturating_add(1);

            // 3. Transparent PBR meshes sorted back-to-front (BlendState::ALPHA_BLENDING, depth writes disabled)
            if !self.transparent_draw_batches.is_empty() {
                pass.set_pipeline(&self.pbr_transparent_pipeline);
                pass.set_bind_group(0, &self.camera_bind_group, &[]);
                pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
                for (mesh_handle, start, end) in &self.transparent_draw_batches {
                    let Some(entry) = self.mesh_cache.get(*mesh_handle) else {
                        continue;
                    };
                    let instance_count = end.saturating_sub(*start);
                    pass.set_vertex_buffer(0, entry.vertex_buffer.slice(..));
                    pass.set_index_buffer(entry.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..entry.index_count, 0, *start..*end);
                    stats.draw_calls = stats.draw_calls.saturating_add(1);
                    stats.instanced_batches = stats.instanced_batches.saturating_add(1);
                    stats.instances_drawn = stats.instances_drawn.saturating_add(instance_count);
                    stats.triangles = stats
                        .triangles
                        .saturating_add((entry.index_count / 3).saturating_mul(instance_count));
                }
            }

            // 4. Grid, wireframes, colliders, selection boxes, and gizmos
            if line_count > 0
                && let Some((line_buf, _)) = &self.line_vertex_buffer
            {
                pass.set_pipeline(&self.lines_pipeline);
                pass.set_bind_group(0, &self.line_camera_bind_group, &[]);
                pass.set_vertex_buffer(0, line_buf.slice(..));
                pass.draw(0..line_count, 0..1);
                stats.draw_calls = stats.draw_calls.saturating_add(1);
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        let _ = self.mesh_cache.end_frame_and_evict();
        Ok(stats)
    }

    /// Render the world into an offscreen RGBA8 buffer and read it back to CPU memory.
    #[allow(clippy::too_many_arguments)]
    pub fn render_world_to_rgba(
        &mut self,
        world: &AurexWorld,
        asset_db: Option<&AssetDatabase>,
        camera: &ViewportCamera,
        render_mode: RenderMode,
        selected: &[EntityUuid],
        gizmo_mode: Option<&str>,
        width: u32,
        height: u32,
    ) -> EngineResult<(Vec<u8>, RenderStats)> {
        if width == 0 || height == 0 {
            return Err(EngineError::invalid_input(
                "Offscreen render dimensions must be greater than zero",
            ));
        }

        self.ensure_offscreen_color(width, height);
        let color_view = self
            .offscreen_color
            .as_ref()
            .map(|c| c.view.clone())
            .ok_or_else(|| {
                EngineError::new(
                    ErrorCode::RenderFailure,
                    "Offscreen color target was not initialized",
                )
            })?;

        let stats = self.render_world_to_target(
            world,
            asset_db,
            camera,
            render_mode,
            selected,
            gizmo_mode,
            &color_view,
            width,
            height,
        )?;

        let color_texture = self
            .offscreen_color
            .as_ref()
            .map(|c| &c.texture)
            .ok_or_else(|| {
                EngineError::new(
                    ErrorCode::RenderFailure,
                    "Offscreen color texture missing during readback",
                )
            })?;

        let bytes_per_pixel = 4_u32;
        let unpadded_bytes_per_row = width.saturating_mul(bytes_per_pixel);
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let buffer_size = u64::from(padded_bytes_per_row) * u64::from(height);

        let staging_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aurex_readback_staging"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aurex_readback_encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: color_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = staging_buffer.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(5)),
        });

        let map_result = rx.recv().map_err(|e| {
            EngineError::new(
                ErrorCode::RenderFailure,
                format!("GPU readback channel failed: {e}"),
            )
        })?;
        map_result.map_err(|e| {
            EngineError::new(
                ErrorCode::RenderFailure,
                format!("GPU buffer map failed: {e}"),
            )
        })?;

        let mapped = slice.get_mapped_range().map_err(|e| {
            EngineError::new(
                ErrorCode::RenderFailure,
                format!("Failed to access mapped GPU readback buffer: {e}"),
            )
        })?;
        let row_bytes = unpadded_bytes_per_row as usize;
        let stride = padded_bytes_per_row as usize;
        let mut rgba = vec![0_u8; row_bytes * (height as usize)];

        let swap_bgra = matches!(
            self.target_format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );

        for y in 0..(height as usize) {
            let src_start = y * stride;
            let dst_start = y * row_bytes;
            rgba[dst_start..dst_start + row_bytes]
                .copy_from_slice(&mapped[src_start..src_start + row_bytes]);
            if swap_bgra {
                for px in rgba[dst_start..dst_start + row_bytes]
                    .as_chunks_mut::<4>()
                    .0
                {
                    px.swap(0, 2);
                }
            }
        }
        drop(mapped);
        staging_buffer.unmap();

        Ok((rgba, stats))
    }

    /// Encode an RGBA8 buffer to a PNG file on disk.
    pub fn save_rgba_as_png(rgba: &[u8], width: u32, height: u32, path: &Path) -> EngineResult<()> {
        let expected_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| EngineError::invalid_input("Image dimensions overflow usize"))?;
        if rgba.len() != expected_len {
            return Err(EngineError::invalid_input(format!(
                "Expected {expected_len} RGBA bytes for {width}x{height}, got {}",
                rgba.len()
            )));
        }

        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }

        let img = image::RgbaImage::from_raw(width, height, rgba.to_vec()).ok_or_else(|| {
            EngineError::invalid_input("Failed to construct RGBA image buffer from slice")
        })?;
        img.save_with_format(path, image::ImageFormat::Png)
            .map_err(|e| {
                EngineError::new(
                    ErrorCode::IoFailure,
                    format!("Failed to write PNG '{}': {e}", path.display()),
                )
            })
    }

    fn resolve_entity_mesh(
        &mut self,
        mesh_comp: &aurex_ecs::ComponentInstance,
        asset_db: Option<&AssetDatabase>,
    ) -> Option<MeshHandle> {
        if let Some(PropertyValue::AssetRef(Some(asset_id))) = mesh_comp.fields.get("mesh_asset") {
            if let Some(handle) = self.mesh_cache.get_resident_asset_and_touch(*asset_id) {
                return Some(handle);
            }
            if let Some(db) = asset_db
                && let Ok(mesh_data) = db.load_mesh_data(*asset_id)
                && let Some(handle) =
                    self.ensure_asset_mesh(*asset_id, &mesh_data, DEFAULT_FRAME_UPLOAD_BUDGET)
            {
                return Some(handle);
            }
        }

        let prim_name = match mesh_comp.fields.get("primitive") {
            Some(PropertyValue::Enum { selected, .. }) => selected.as_str(),
            Some(PropertyValue::String(s)) => s.as_str(),
            _ => "cube",
        };
        let kind = PrimitiveKind::from_name(prim_name)?;
        self.ensure_primitive_mesh(kind, DEFAULT_FRAME_UPLOAD_BUDGET)
    }

    fn resolve_wireframe_cpu_mesh(
        &mut self,
        handle: MeshHandle,
        asset_db: Option<&AssetDatabase>,
    ) -> Option<Arc<MeshData>> {
        if let Some(cached) = self.cpu_mesh_cache.get_and_touch(handle) {
            return Some(cached);
        }
        let mesh = match self.mesh_cache.source_of(handle)? {
            MeshSourceKey::Primitive(kind) => build_primitive_mesh(kind),
            MeshSourceKey::Asset(asset_id) => asset_db?.load_mesh_data(asset_id).ok()?,
            MeshSourceKey::Named => return None,
        };
        Some(self.cpu_mesh_cache.insert(handle, mesh))
    }

    fn ensure_depth_target(&mut self, width: u32, height: u32) {
        let needs_recreate = match &self.depth_target {
            Some(existing) => existing.width != width || existing.height != height,
            None => true,
        };
        if !needs_recreate {
            return;
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aurex_depth_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.depth_target = Some(CachedTextureTarget {
            width,
            height,
            _texture: texture,
            view,
        });
    }

    fn ensure_offscreen_color(&mut self, width: u32, height: u32) {
        let needs_recreate = match &self.offscreen_color {
            Some(existing) => existing.width != width || existing.height != height,
            None => true,
        };
        if !needs_recreate {
            return;
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aurex_offscreen_color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.offscreen_color = Some(CachedOffscreenColor {
            width,
            height,
            texture,
            view,
        });
    }

    fn ensure_instance_capacity(&mut self, needed_instances: usize) {
        if needed_instances <= self.instance_capacity {
            return;
        }
        let new_capacity = needed_instances.max(256).next_power_of_two();
        self.instance_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aurex_instance_vb"),
            size: (new_capacity * std::mem::size_of::<ObjectInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.instance_capacity = new_capacity;
        self.last_uploaded_instance_bytes.clear();
    }

    fn ensure_line_vertex_capacity(&mut self, needed_bytes: usize) {
        let aligned = align_up(needed_bytes, 4).max(256);
        let needs_recreate = match &self.line_vertex_buffer {
            Some((_, cap)) => *cap < aligned,
            None => true,
        };
        if !needs_recreate {
            return;
        }
        let new_cap = aligned.next_power_of_two();
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aurex_line_vertex_buffer"),
            size: new_cap as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.line_vertex_buffer = Some((buffer, new_cap));
    }
}

fn is_small_detail_culled(
    profile: RenderingProfile,
    world_min: [f32; 3],
    world_max: [f32; 3],
    cam_pos: Vec3,
) -> bool {
    if profile != RenderingProfile::LowSpec {
        return false;
    }
    let center = Vec3::from_array([
        (world_min[0] + world_max[0]) * 0.5,
        (world_min[1] + world_max[1]) * 0.5,
        (world_min[2] + world_max[2]) * 0.5,
    ]);
    let ext = Vec3::from_array([
        world_max[0] - world_min[0],
        world_max[1] - world_min[1],
        world_max[2] - world_min[2],
    ])
    .length();
    (center - cam_pos).length() > 180.0 && ext < 2.0
}

fn extract_directional_light(world: &AurexWorld) -> (Vec3, [f32; 4]) {
    for entity_ref in world.world.iter_entities() {
        let Some(meta) = entity_ref.get::<EntityMeta>() else {
            continue;
        };
        if !meta.enabled {
            continue;
        }
        let Some(dyn_comps) = entity_ref.get::<DynamicComponents>() else {
            continue;
        };
        let Some(light) = dyn_comps.get("aurex.light") else {
            continue;
        };
        if !light.enabled {
            continue;
        }
        let is_directional = matches!(
            light.fields.get("kind"),
            Some(PropertyValue::Enum { selected, .. }) if selected == "directional"
        );
        if !is_directional {
            continue;
        }
        let dir = entity_ref
            .get::<Transform3D>()
            .map(|t| (t.rotation_quat() * Vec3::NEG_Z).normalize_or_zero())
            .filter(|v| v.length_squared() > 1e-6)
            .unwrap_or_else(|| Vec3::new(-0.4, -0.8, -0.35).normalize());
        let color = match light.fields.get("color") {
            Some(PropertyValue::ColorRgba(c)) => [
                sanitize_scalar(c[0], 0.0, 1.0e4, 1.0),
                sanitize_scalar(c[1], 0.0, 1.0e4, 0.96),
                sanitize_scalar(c[2], 0.0, 1.0e4, 0.88),
                1.0,
            ],
            _ => [1.0, 0.96, 0.88, 1.0],
        };
        let intensity = match light.fields.get("intensity") {
            Some(PropertyValue::Float(v)) => sanitize_scalar(*v as f32, 0.0, 1.0e4, 3.2),
            _ => 3.2,
        };
        return (dir, [color[0], color[1], color[2], intensity]);
    }

    (
        Vec3::new(-0.58, -0.72, -0.38).normalize(),
        [1.0, 0.96, 0.90, 3.6],
    )
}

#[cfg(test)]
mod shadow_stability_tests {
    use super::{
        ObjectInstance, alpha_blend_color_target_state, compute_normal_matrix,
        linear_to_srgb_channel, opaque_color_target_state, srgb_to_linear_channel,
        transform_world_normal,
    };
    use glam::{Mat3, Mat4, Quat, Vec3};

    #[test]
    fn opaque_and_transparent_blend_states_and_srgb_round_trip() {
        assert_eq!(
            opaque_color_target_state(wgpu::TextureFormat::Rgba8Unorm).blend,
            Some(wgpu::BlendState::REPLACE)
        );
        assert_eq!(
            alpha_blend_color_target_state(wgpu::TextureFormat::Rgba8Unorm).blend,
            Some(wgpu::BlendState::ALPHA_BLENDING)
        );
        let lin = srgb_to_linear_channel(0.5);
        assert!((lin - 0.214_041_14).abs() < 1.0e-5);
        assert!((linear_to_srgb_channel(lin) - 0.5).abs() < 1.0e-5);
    }

    #[test]
    fn object_instance_layout_matches_struct_size() {
        let layout = ObjectInstance::layout();
        assert_eq!(
            layout.array_stride as usize,
            std::mem::size_of::<ObjectInstance>()
        );
        assert_eq!(layout.array_stride, 132);
        assert_eq!(layout.attributes.len(), 9);
    }

    #[test]
    fn normal_matrix_preserves_tangent_orthogonality_under_non_uniform_and_sheared_scales() {
        let transforms = [
            Mat4::from_scale_rotation_translation(
                Vec3::new(10.0, 0.2, 1.0),
                Quat::from_euler(glam::EulerRot::YXZ, 0.4, -0.7, 0.3),
                Vec3::new(3.0, -2.0, 5.0),
            ),
            Mat4::from_scale_rotation_translation(
                Vec3::new(0.05, 25.0, 2.5),
                Quat::from_euler(glam::EulerRot::YXZ, -1.1, 0.5, -0.8),
                Vec3::ZERO,
            ),
            // Hierarchy-style sheared transform: non-uniform parent scale * rotated child
            Mat4::from_scale(Vec3::new(8.0, 0.25, 1.5))
                * Mat4::from_rotation_z(0.65)
                * Mat4::from_rotation_x(-0.45)
                * Mat4::from_scale(Vec3::new(0.5, 4.0, 1.0)),
            // Extreme scale ratio tested for numerical stability
            Mat4::from_scale(Vec3::new(1.0e5, 1.0e-5, 1.0)),
        ];

        let basis_dirs = [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::new(1.0, 1.0, 0.0).normalize(),
            Vec3::new(1.0, 0.4, -0.7).normalize(),
            Vec3::new(-0.3, 0.8, 0.5).normalize(),
        ];

        for model in transforms {
            let normal_mat = compute_normal_matrix(model);
            assert!(normal_mat.is_finite());
            let linear = Mat3::from_mat4(model);
            let exact_inv_t = linear.inverse().transpose();

            for n in basis_dirs {
                let n_world = transform_world_normal(normal_mat, n);
                assert!(n_world.is_finite());
                assert!((n_world.length() - 1.0).abs() < 1.0e-5);

                let exact_n = (exact_inv_t * n).normalize();
                assert!(
                    n_world.dot(exact_n) > 0.9999,
                    "world normal {n_world:?} diverged from exact inverse-transpose {exact_n:?}"
                );

                // Any tangent orthogonal to `n` in local space must stay orthogonal in world space
                let helper = if n.abs().x < 0.9 { Vec3::X } else { Vec3::Y };
                let t1 = n.cross(helper).normalize();
                let t2 = n.cross(t1).normalize();
                for t in [t1, t2] {
                    let t_world = model.transform_vector3(t).normalize();
                    let cos_angle = n_world.dot(t_world).abs();
                    assert!(
                        cos_angle < 1.0e-4,
                        "transformed normal {n_world:?} not orthogonal to tangent {t_world:?}: cos={cos_angle}"
                    );
                }
            }
        }
    }

    #[test]
    fn normal_matrix_handles_negative_mirrored_scales_correctly() {
        let mirrored_scales = [
            Vec3::new(-1.0, 2.0, 1.0),
            Vec3::new(1.0, -3.0, 1.0),
            Vec3::new(1.0, 1.0, -4.0),
            Vec3::new(-2.0, -0.5, 4.0),
            Vec3::new(-1.0, -1.0, -1.0),
        ];

        let rot = Quat::from_euler(glam::EulerRot::YXZ, 0.5, -0.3, 0.2);
        let test_normals = [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::new(1.0, 1.0, 1.0).normalize(),
            Vec3::new(-0.6, 0.5, 0.4).normalize(),
        ];

        for scale in mirrored_scales {
            let model = Mat4::from_scale_rotation_translation(scale, rot, Vec3::ZERO);
            let normal_mat = compute_normal_matrix(model);
            let exact_inv_t = Mat3::from_mat4(model).inverse().transpose();

            for n in test_normals {
                let n_world = transform_world_normal(normal_mat, n);
                let exact_n = (exact_inv_t * n).normalize();
                assert!(
                    n_world.dot(exact_n) > 0.9999,
                    "mirrored scale {scale:?}: expected {exact_n:?}, got {n_world:?}"
                );

                let helper = if n.abs().x < 0.9 { Vec3::X } else { Vec3::Y };
                let t_world = model
                    .transform_vector3(n.cross(helper).normalize())
                    .normalize();
                assert!(n_world.dot(t_world).abs() < 1.0e-5);
            }
        }
    }

    #[test]
    fn normal_matrix_guards_degenerate_singular_and_non_finite_matrices() {
        // Single-axis zero scale (flattened along Y): Y-normals remain valid +/-Y,
        // collapsed-axis normals fall back cleanly without NaN.
        for scale in [Vec3::new(10.0, 0.0, 1.0), Vec3::new(-2.0, 0.0, 1.0)] {
            let model = Mat4::from_scale(scale);
            let normal_mat = compute_normal_matrix(model);
            assert!(normal_mat.is_finite());

            let ny = transform_world_normal(normal_mat, Vec3::Y);
            assert!(ny.is_finite() && (ny.length() - 1.0).abs() < 1.0e-5);
            assert!(ny.y.abs() > 0.999);

            let nx = transform_world_normal(normal_mat, Vec3::X);
            assert!(nx.is_finite() && (nx.length() - 1.0).abs() < 1.0e-5);
        }

        // Rank-1, rank-0, and non-finite matrices never yield NaN/Inf
        let degenerate_models = [
            Mat4::from_scale(Vec3::new(5.0, 0.0, 0.0)),
            Mat4::from_scale(Vec3::ZERO),
            Mat4::ZERO,
            Mat4::from_scale(Vec3::new(f32::NAN, 1.0, 1.0)),
            Mat4::from_scale(Vec3::new(f32::INFINITY, 1.0, 1.0)),
        ];
        for model in degenerate_models {
            let normal_mat = compute_normal_matrix(model);
            assert!(normal_mat.is_finite());
            for n in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ZERO, Vec3::NAN] {
                let out = transform_world_normal(normal_mat, n);
                assert!(
                    out.is_finite() && (out.length() - 1.0).abs() < 1.0e-5,
                    "expected finite unit normal for {n:?}, got {out:?}"
                );
            }
        }
    }
}

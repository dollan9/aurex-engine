#![forbid(unsafe_code)]

use aurex_core::{AssetId, EngineResult};
use aurex_ecs::{AurexWorld, PropertyValue, Transform3D};
use aurex_rendering::{
    AurexGpuRenderer, CameraMode, CameraProjection, Frustum, GizmoMode, MaterialConnection,
    MaterialGraph, MaterialNode, MaterialNodeKind, MeshLodSelector, ParticleEmitterConfig,
    ParticleSystemRuntime, PrimitiveKind, RenderMode, SHADOW_CASCADE_COUNT, ToneMapMode,
    ViewportCamera, aces_filmic_tonemap, agx_tonemap, alpha_blend_color_target_state,
    apply_tonemap, build_gizmo_lines, build_grid_lines, build_primitive_mesh,
    compute_cascaded_shadow_matrices, compute_normal_matrix, evaluate_sky_ray_dir,
    linear_to_srgb_channel, linear_to_srgb_rgb, linear_to_srgb_rgba, opaque_color_target_state,
    ray_aabb_intersect, sky_view_projection_inverse, srgb_to_linear_channel, srgb_to_linear_rgb,
    srgb_to_linear_rgba, transform_aabb, transform_world_normal,
};
use std::collections::HashSet;
use std::sync::Arc;

#[test]
fn frustum_picking_lod_materials_and_particles() -> EngineResult<()> {
    // 1. Camera + Frustum culling
    let mut camera = ViewportCamera {
        position: [0.0, 2.0, 8.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        orbit_target: [0.0, 0.0, 0.0],
        orbit_distance: 8.0,
        mode: CameraMode::FreeFly,
        projection: CameraProjection::Perspective {
            fov_deg: 60.0,
            near: 0.1,
            far: 200.0,
        },
    };
    camera.look_at([0.0, 0.0, 0.0]);
    let frustum = Frustum::from_view_proj(camera.view_proj(16.0 / 9.0));

    assert!(frustum.intersects_aabb([-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]));
    assert!(!frustum.intersects_aabb([-1.0, -1.0, 25.0], [1.0, 1.0, 27.0]));
    assert!(!frustum.intersects_aabb([60.0, -1.0, -1.0], [62.0, 1.0, 1.0]));

    // 2. Screen-ray picking against AABB
    let (ray_origin, ray_dir) = camera.screen_ray(0.0, 0.0, 16.0 / 9.0);
    let hit = ray_aabb_intersect(ray_origin, ray_dir, [-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]);
    assert!(hit.is_some());
    let miss = ray_aabb_intersect(ray_origin, ray_dir, [10.0, 10.0, -0.5], [11.0, 11.0, 0.5]);
    assert!(miss.is_none());

    // 3. Mesh LOD selection (LOD0..LOD3)
    let lod = MeshLodSelector::default();
    assert_eq!(lod.select_lod(5.0), 0);
    assert_eq!(lod.select_lod(40.0), 1);
    assert_eq!(lod.select_lod(120.0), 2);
    assert_eq!(lod.select_lod(300.0), 3);

    // 4. Primitives, Grid, and Gizmo geometry builders
    for kind in [
        PrimitiveKind::Cube,
        PrimitiveKind::Sphere,
        PrimitiveKind::Capsule,
        PrimitiveKind::Cylinder,
        PrimitiveKind::Plane,
        PrimitiveKind::Cone,
    ] {
        let mesh = build_primitive_mesh(kind);
        assert!(!mesh.positions.is_empty());
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        assert_eq!(mesh.positions.len(), mesh.uvs.len());
        assert!(!mesh.indices.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
    }
    let grid = build_grid_lines(8, 1.0, 4);
    assert!(!grid.is_empty());

    let move_gizmo = build_gizmo_lines([0.0, 0.0, 0.0], GizmoMode::Move, 1.5);
    assert!(
        move_gizmo
            .iter()
            .any(|v| v.color[0] > 0.9 && v.color[1] < 0.3)
    );
    assert!(
        move_gizmo
            .iter()
            .any(|v| v.color[1] > 0.8 && v.color[0] < 0.3)
    );
    assert!(
        move_gizmo
            .iter()
            .any(|v| v.color[2] > 0.9 && v.color[0] < 0.3)
    );
    assert!(!build_gizmo_lines([0.0, 0.0, 0.0], GizmoMode::Rotate, 1.5).is_empty());
    assert!(!build_gizmo_lines([0.0, 0.0, 0.0], GizmoMode::Scale, 1.5).is_empty());

    // 5. MaterialGraph evaluation
    let graph = MaterialGraph {
        nodes: vec![
            MaterialNode::color_constant(1, [0.8, 0.2, 0.2, 1.0]),
            MaterialNode::color_constant(2, [0.2, 0.8, 0.4, 1.0]),
            MaterialNode::scalar(3, 0.5),
            MaterialNode {
                id: 4,
                kind: MaterialNodeKind::Lerp,
                label: "Blend".to_string(),
                color: [1.0; 4],
                scalar: 0.5,
                texture_asset: None,
            },
            MaterialNode::scalar(5, 0.85),
            MaterialNode {
                id: 6,
                kind: MaterialNodeKind::Fresnel,
                label: "Rim".to_string(),
                color: [1.0; 4],
                scalar: 2.0,
                texture_asset: None,
            },
            MaterialNode::scalar(7, 0.25),
            MaterialNode::pbr_output(8),
        ],
        connections: vec![
            MaterialConnection {
                from_node: 1,
                from_slot: "out".to_string(),
                to_node: 4,
                to_slot: "a".to_string(),
            },
            MaterialConnection {
                from_node: 2,
                from_slot: "out".to_string(),
                to_node: 4,
                to_slot: "b".to_string(),
            },
            MaterialConnection {
                from_node: 3,
                from_slot: "out".to_string(),
                to_node: 4,
                to_slot: "t".to_string(),
            },
            MaterialConnection {
                from_node: 4,
                from_slot: "out".to_string(),
                to_node: 8,
                to_slot: "albedo".to_string(),
            },
            MaterialConnection {
                from_node: 5,
                from_slot: "out".to_string(),
                to_node: 8,
                to_slot: "metallic".to_string(),
            },
            MaterialConnection {
                from_node: 7,
                from_slot: "out".to_string(),
                to_node: 8,
                to_slot: "roughness".to_string(),
            },
            MaterialConnection {
                from_node: 6,
                from_slot: "out".to_string(),
                to_node: 8,
                to_slot: "emissive".to_string(),
            },
        ],
    };
    let params = graph.evaluate_pbr_params();
    assert!((params.albedo[0] - 0.5).abs() < 1e-4);
    assert!((params.albedo[1] - 0.5).abs() < 1e-4);
    assert!((params.metallic - 0.85).abs() < 1e-4);
    assert!((params.roughness - 0.25).abs() < 1e-4);
    assert!(params.emissive > 0.1);

    // 6. Particle system stepping and billboard generation
    let cfg = ParticleEmitterConfig {
        max_particles: 32,
        emit_rate: 20.0,
        lifetime_secs: 0.5,
        ..ParticleEmitterConfig::default()
    };
    let mut particles = ParticleSystemRuntime::new(cfg, [0.0, 1.0, 0.0]);
    particles.step(0.25);
    assert_eq!(particles.active_count(), 5);
    let (verts, inds) = particles.build_billboard_vertices([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    assert_eq!(verts.len(), 20);
    assert_eq!(inds.len(), 30);

    // Advance past lifetime without emitting further
    particles.config.emit_rate = 0.0;
    particles.step(0.6);
    assert_eq!(particles.active_count(), 0);

    Ok(())
}

#[test]
fn headless_gpu_render_world_and_save_png() -> EngineResult<()> {
    let mut renderer = AurexGpuRenderer::new_headless()?;

    let mut world = AurexWorld::new();

    // Directional sun light
    let sun = world.spawn_named(
        "SunLight",
        Transform3D {
            position: [0.0, 10.0, 0.0],
            rotation_deg: [-50.0, 30.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
    );
    world.add_component(sun, "aurex.light")?;
    world.set_property(
        sun,
        "aurex.light",
        "kind",
        PropertyValue::Enum {
            selected: "directional".to_string(),
            variants: vec![
                "directional".to_string(),
                "point".to_string(),
                "spot".to_string(),
            ],
        },
    )?;
    world.set_property(sun, "aurex.light", "intensity", PropertyValue::Float(3.5))?;

    // GroundPlane (`plane`)
    let ground = world.spawn_named(
        "GroundPlane",
        Transform3D {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [20.0, 1.0, 20.0],
        },
    );
    world.add_component(ground, "aurex.mesh_renderer")?;
    world.set_property(
        ground,
        "aurex.mesh_renderer",
        "primitive",
        PropertyValue::Enum {
            selected: "plane".to_string(),
            variants: vec!["plane".to_string()],
        },
    )?;
    world.set_property(
        ground,
        "aurex.mesh_renderer",
        "albedo",
        PropertyValue::ColorRgba([0.32, 0.36, 0.30, 1.0]),
    )?;
    world.set_property(
        ground,
        "aurex.mesh_renderer",
        "roughness",
        PropertyValue::Float(0.85),
    )?;

    // Lit metallic Sphere (`sphere`)
    let sphere = world.spawn_named(
        "MetallicSphere",
        Transform3D {
            position: [-1.4, 1.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.6, 1.6, 1.6],
        },
    );
    world.add_component(sphere, "aurex.mesh_renderer")?;
    world.set_property(
        sphere,
        "aurex.mesh_renderer",
        "primitive",
        PropertyValue::Enum {
            selected: "sphere".to_string(),
            variants: vec!["sphere".to_string()],
        },
    )?;
    world.set_property(
        sphere,
        "aurex.mesh_renderer",
        "albedo",
        PropertyValue::ColorRgba([0.92, 0.72, 0.28, 1.0]),
    )?;
    world.set_property(
        sphere,
        "aurex.mesh_renderer",
        "metallic",
        PropertyValue::Float(0.95),
    )?;
    world.set_property(
        sphere,
        "aurex.mesh_renderer",
        "roughness",
        PropertyValue::Float(0.20),
    )?;

    // Cube (`cube`)
    let cube = world.spawn_named(
        "CrateCube",
        Transform3D {
            position: [1.4, 0.75, 0.0],
            rotation_deg: [0.0, 25.0, 0.0],
            scale: [1.5, 1.5, 1.5],
        },
    );
    world.add_component(cube, "aurex.mesh_renderer")?;
    world.set_property(
        cube,
        "aurex.mesh_renderer",
        "primitive",
        PropertyValue::Enum {
            selected: "cube".to_string(),
            variants: vec!["cube".to_string()],
        },
    )?;
    world.set_property(
        cube,
        "aurex.mesh_renderer",
        "albedo",
        PropertyValue::ColorRgba([0.22, 0.52, 0.88, 1.0]),
    )?;
    world.add_component(cube, "aurex.collider")?;

    let mut camera = ViewportCamera {
        position: [0.0, 2.8, 6.8],
        yaw_deg: 0.0,
        pitch_deg: -18.0,
        orbit_target: [0.0, 0.8, 0.0],
        orbit_distance: 7.0,
        mode: CameraMode::FreeFly,
        projection: CameraProjection::default(),
    };
    camera.look_at([0.0, 0.8, 0.0]);

    let width = 640_u32;
    let height = 360_u32;
    let (rgba, stats) = renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[sphere],
        Some("move"),
        width,
        height,
    )?;

    assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    assert!(stats.draw_calls >= 5);
    assert!(stats.triangles > 100);
    assert!(stats.uploaded_bytes > 0);

    let mut lum_sum = 0.0_f64;
    let mut min_lum = 255.0_f64;
    let mut max_lum = 0.0_f64;
    let mut unique_colors: HashSet<[u8; 3]> = HashSet::new();
    for px in rgba.as_chunks::<4>().0 {
        let lum = 0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
        lum_sum += lum;
        min_lum = min_lum.min(lum);
        max_lum = max_lum.max(lum);
        if unique_colors.len() < 256 {
            unique_colors.insert([px[0], px[1], px[2]]);
        }
    }
    let pixel_count = f64::from(width * height);
    let mean_luminance = lum_sum / pixel_count;
    assert!(
        mean_luminance > 15.0,
        "Expected mean_luminance > 15.0, got {mean_luminance}"
    );
    assert!(
        max_lum - min_lum > 30.0,
        "Expected luminance variation across sky/ground/objects, got min={min_lum}, max={max_lum}"
    );
    assert!(
        unique_colors.len() > 32,
        "Expected varied non-flat image, got only {} distinct sampled colors",
        unique_colors.len()
    );

    let tmp_dir = tempfile::tempdir()?;
    let png_path = tmp_dir.path().join("viewport_render.png");
    AurexGpuRenderer::save_rgba_as_png(&rgba, width, height, &png_path)?;
    let png_bytes = std::fs::read(&png_path)?;
    assert!(png_bytes.starts_with(&[0x89, b'P', b'N', b'G']));

    // Verify diagnostic render modes also succeed cleanly
    for mode in [
        RenderMode::Unlit,
        RenderMode::Wireframe,
        RenderMode::CollisionView,
        RenderMode::NavigationView,
    ] {
        let (mode_rgba, _) = renderer.render_world_to_rgba(
            &world,
            None,
            &camera,
            mode,
            &[cube],
            Some("rotate"),
            320,
            180,
        )?;
        assert_eq!(mode_rgba.len(), 320 * 180 * 4);
    }

    // Verify upload budget enforcement on new meshes
    renderer.reset_frame_upload_budget();
    let test_mesh = build_primitive_mesh(PrimitiveKind::Cone);
    assert!(!renderer.ensure_mesh("budget_tiny", &test_mesh, 8));
    assert!(renderer.ensure_mesh("budget_ok", &test_mesh, 1024 * 1024));

    Ok(())
}

#[test]
fn pipeline_blend_states_srgb_conversions_and_sky_ray_math() {
    // 1. Opaque vs transparent color target blend states
    let opaque_target = opaque_color_target_state(wgpu::TextureFormat::Rgba8Unorm);
    assert_eq!(opaque_target.blend, Some(wgpu::BlendState::REPLACE));
    assert_eq!(opaque_target.write_mask, wgpu::ColorWrites::ALL);

    let transparent_target = alpha_blend_color_target_state(wgpu::TextureFormat::Rgba8Unorm);
    assert_eq!(
        transparent_target.blend,
        Some(wgpu::BlendState::ALPHA_BLENDING)
    );
    assert_eq!(transparent_target.write_mask, wgpu::ColorWrites::ALL);

    // 2. IEC 61966-2-1 sRGB <-> Linear transfer function accuracy & edge cases
    assert_eq!(srgb_to_linear_channel(0.0), 0.0);
    assert_eq!(srgb_to_linear_channel(-0.5), 0.0);
    assert_eq!(srgb_to_linear_channel(f32::NAN), 0.0);
    assert_eq!(linear_to_srgb_channel(0.0), 0.0);
    assert_eq!(linear_to_srgb_channel(-0.5), 0.0);
    assert_eq!(linear_to_srgb_channel(f32::NAN), 0.0);
    assert!((srgb_to_linear_channel(1.0) - 1.0).abs() < 1.0e-6);
    assert!((linear_to_srgb_channel(1.0) - 1.0).abs() < 1.0e-6);

    // Mid-gray 0.5 sRGB is ~0.21404114 linear
    let mid_linear = srgb_to_linear_channel(0.5);
    assert!(
        (mid_linear - 0.214_041_14).abs() < 1.0e-5,
        "Expected 0.5 sRGB -> ~0.21404114 linear, got {mid_linear}"
    );
    assert!((linear_to_srgb_channel(mid_linear) - 0.5).abs() < 1.0e-5);

    // Piecewise threshold continuity around 0.04045 sRGB / 0.0031308 linear
    let lo_srgb = srgb_to_linear_channel(0.04045);
    let hi_srgb = srgb_to_linear_channel(0.0404501);
    assert!((hi_srgb - lo_srgb).abs() < 1.0e-6);

    // Monotonicity and round-trip across [0, 1]
    let mut prev_lin = -1.0_f32;
    for step in 0..=255 {
        let srgb = (step as f32) / 255.0;
        let lin = srgb_to_linear_channel(srgb);
        assert!(lin >= prev_lin);
        prev_lin = lin;
        let round_trip = linear_to_srgb_channel(lin);
        assert!(
            (round_trip - srgb).abs() < 1.0e-5,
            "sRGB round-trip drift at {srgb}: got {round_trip}"
        );
    }

    // RGBA conversion preserves alpha untouched
    let rgba_srgb = [0.5, 0.25, 0.75, 0.37];
    let rgba_lin = srgb_to_linear_rgba(rgba_srgb);
    assert!((rgba_lin[3] - 0.37).abs() < 1.0e-6);
    let rgba_back = linear_to_srgb_rgba(rgba_lin);
    for i in 0..4 {
        assert!((rgba_back[i] - rgba_srgb[i]).abs() < 1.0e-5);
    }
    let rgb_lin = srgb_to_linear_rgb([0.5, 0.5, 0.5]);
    let rgb_back = linear_to_srgb_rgb(rgb_lin);
    assert!((rgb_back[0] - 0.5).abs() < 1.0e-5);

    // ACES filmic tone map bounds
    let aces_zero = aces_filmic_tonemap([0.0, 0.0, 0.0]);
    assert_eq!(aces_zero, [0.0, 0.0, 0.0]);
    let aces_hdr = aces_filmic_tonemap([0.2, 1.0, 12.0]);
    assert!(aces_hdr[0] > 0.0 && aces_hdr[0] < aces_hdr[1]);
    assert!(aces_hdr[1] < aces_hdr[2] && aces_hdr[2] <= 1.0);

    // 3. Sky ray projection responds to camera pitch and ignores camera translation
    let aspect = 16.0 / 9.0;
    let cam_origin = ViewportCamera {
        position: [0.0, 2.0, 0.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        ..ViewportCamera::default()
    };
    let cam_translated = ViewportCamera {
        position: [15_000.0, -420.0, -28_000.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        ..ViewportCamera::default()
    };
    let inv_origin = sky_view_projection_inverse(&cam_origin, aspect);
    let inv_translated = sky_view_projection_inverse(&cam_translated, aspect);
    let ray_a = evaluate_sky_ray_dir(inv_origin, 0.25, -0.35);
    let ray_b = evaluate_sky_ray_dir(inv_translated, 0.25, -0.35);
    assert!(
        (ray_a - ray_b).length() < 1.0e-5,
        "Sky ray direction must be translation-invariant: {ray_a:?} vs {ray_b:?}"
    );

    // Level camera: screen center looks at horizon (y == 0), top looks up (y > 0), bottom looks down (y < 0)
    let center_level = evaluate_sky_ray_dir(inv_origin, 0.0, 0.0);
    let top_level = evaluate_sky_ray_dir(inv_origin, 0.0, 0.9);
    let bottom_level = evaluate_sky_ray_dir(inv_origin, 0.0, -0.9);
    assert!(center_level.y.abs() < 1.0e-4);
    assert!(top_level.y > 0.35);
    assert!(bottom_level.y < -0.35);

    // Pitch +60 deg: screen center points up into upper sky hemisphere
    let cam_up = ViewportCamera {
        pitch_deg: 60.0,
        ..cam_origin.clone()
    };
    let center_up = evaluate_sky_ray_dir(sky_view_projection_inverse(&cam_up, aspect), 0.0, 0.0);
    assert!(
        (center_up.y - 60.0_f32.to_radians().sin()).abs() < 1.0e-3,
        "Expected center ray elevation sin(60 deg) ~ 0.866, got {}",
        center_up.y
    );

    // Pitch -60 deg: screen center points down into ground hemisphere
    let cam_down = ViewportCamera {
        pitch_deg: -60.0,
        ..cam_origin
    };
    let center_down =
        evaluate_sky_ray_dir(sky_view_projection_inverse(&cam_down, aspect), 0.0, 0.0);
    assert!(
        (center_down.y + 60.0_f32.to_radians().sin()).abs() < 1.0e-3,
        "Expected center ray elevation -sin(60 deg) ~ -0.866, got {}",
        center_down.y
    );
}

#[test]
fn headless_gpu_opaque_blend_srgb_parity_and_sky_horizon_regression() -> EngineResult<()> {
    let mut renderer = AurexGpuRenderer::new_headless()?;
    let width = 128_u32;
    let height = 128_u32;
    let center_idx = (((height / 2) * width + (width / 2)) * 4) as usize;

    // 1. Sky horizon shifts with camera pitch (+/- 60 deg) and has zero NaN/clamping seam
    let empty_world = AurexWorld::new();
    let cam_level = ViewportCamera {
        position: [0.0, 2.0, 0.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        ..ViewportCamera::default()
    };
    let cam_pitch_up = ViewportCamera {
        pitch_deg: 60.0,
        ..cam_level.clone()
    };
    let cam_pitch_down = ViewportCamera {
        pitch_deg: -60.0,
        ..cam_level.clone()
    };

    let (sky_level, _) = renderer.render_world_to_rgba(
        &empty_world,
        None,
        &cam_level,
        RenderMode::Unlit,
        &[],
        None,
        width,
        height,
    )?;
    let (sky_up, _) = renderer.render_world_to_rgba(
        &empty_world,
        None,
        &cam_pitch_up,
        RenderMode::Unlit,
        &[],
        None,
        width,
        height,
    )?;
    let (sky_down, _) = renderer.render_world_to_rgba(
        &empty_world,
        None,
        &cam_pitch_down,
        RenderMode::Unlit,
        &[],
        None,
        width,
        height,
    )?;

    let pixel_lum = |buf: &[u8], idx: usize| -> f32 {
        0.2126 * f32::from(buf[idx])
            + 0.7152 * f32::from(buf[idx + 1])
            + 0.0722 * f32::from(buf[idx + 2])
    };
    // Sample x = width/2 + 8 to avoid the world-space Z axis grid line at x = 0
    let sample_x = (width / 2 + 8) as usize;
    let row_px = |y: u32| -> usize { ((y as usize) * (width as usize) + sample_x) * 4 };
    let lum_horizon = pixel_lum(&sky_level, row_px(height / 2));
    let lum_up_center = pixel_lum(&sky_up, row_px(height / 2));
    let lum_down_center = pixel_lum(&sky_down, row_px(height / 2));

    // At pitch 0, screen center is the bright atmospheric horizon; pitching +60 deg or -60 deg
    // moves the screen center away from the horizon toward the darker zenith or ground.
    assert!(
        lum_horizon > lum_up_center + 15.0,
        "Expected level horizon center ({lum_horizon}) brighter than +60 deg zenith ({lum_up_center})"
    );
    assert!(
        lum_horizon > lum_down_center + 15.0,
        "Expected level horizon center ({lum_horizon}) brighter than -60 deg ground ({lum_down_center})"
    );

    // Verify smooth vertical sky gradient across the upper hemisphere (no sudden horizon seam jump)
    let mut max_step_delta = 0.0_f32;
    for y in 4..(height / 2) {
        let l0 = pixel_lum(&sky_level, row_px(y));
        let l1 = pixel_lum(&sky_level, row_px(y + 1));
        max_step_delta = max_step_delta.max((l1 - l0).abs());
    }
    assert!(
        max_step_delta < 12.0,
        "Expected smooth sky gradient without seam jumps, max adjacent row delta was {max_step_delta}"
    );

    // 2. Opaque BlendState::REPLACE verification:
    // An opaque cube with low alpha (0.15) must still render 100% opaque (identical RGB to alpha 1.0, output alpha == 255).
    let mut world_opaque = AurexWorld::new();
    let cube = world_opaque.spawn_named(
        "FrontCube",
        Transform3D {
            position: [0.0, 2.0, -2.5],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [2.0, 2.0, 2.0],
        },
    );
    world_opaque.add_component(cube, "aurex.mesh_renderer")?;
    world_opaque.set_property(
        cube,
        "aurex.mesh_renderer",
        "primitive",
        PropertyValue::Enum {
            selected: "cube".to_string(),
            variants: vec!["cube".to_string()],
        },
    )?;
    world_opaque.set_property(
        cube,
        "aurex.mesh_renderer",
        "albedo",
        PropertyValue::ColorRgba([0.85, 0.20, 0.20, 1.0]),
    )?;

    let (rgba_full_alpha, _) = renderer.render_world_to_rgba(
        &world_opaque,
        None,
        &cam_level,
        RenderMode::Unlit,
        &[],
        None,
        width,
        height,
    )?;

    world_opaque.set_property(
        cube,
        "aurex.mesh_renderer",
        "albedo",
        PropertyValue::ColorRgba([0.85, 0.20, 0.20, 0.15]),
    )?;
    let (rgba_low_alpha_opaque, _) = renderer.render_world_to_rgba(
        &world_opaque,
        None,
        &cam_level,
        RenderMode::Unlit,
        &[],
        None,
        width,
        height,
    )?;

    assert_eq!(rgba_low_alpha_opaque[center_idx + 3], 255);
    assert_eq!(
        &rgba_full_alpha[center_idx..center_idx + 4],
        &rgba_low_alpha_opaque[center_idx..center_idx + 4],
        "Opaque pipeline with BlendState::REPLACE must not alpha-blend when alpha < 1.0"
    );

    // When alpha_mode is explicitly set to "blend", the transparent pipeline alpha-blends with the sky backdrop.
    if let Some(entity) = world_opaque.identities.get_entity(cube)
        && let Some(mut dyn_comps) = world_opaque
            .world
            .get_mut::<aurex_ecs::DynamicComponents>(entity)
        && let Some(mesh_comp) = dyn_comps.get_mut("aurex.mesh_renderer")
    {
        mesh_comp.fields.insert(
            "alpha_mode".to_string(),
            PropertyValue::String("blend".to_string()),
        );
    }
    let (rgba_transparent_blend, _) = renderer.render_world_to_rgba(
        &world_opaque,
        None,
        &cam_level,
        RenderMode::Unlit,
        &[],
        None,
        width,
        height,
    )?;
    assert!(
        rgba_transparent_blend[center_idx] < rgba_full_alpha[center_idx].saturating_sub(40),
        "Transparent pipeline must blend red cube with cooler sky backdrop"
    );

    // Restore opaque mode for sRGB vs hardware-sRGB lit parity check
    if let Some(entity) = world_opaque.identities.get_entity(cube)
        && let Some(mut dyn_comps) = world_opaque
            .world
            .get_mut::<aurex_ecs::DynamicComponents>(entity)
        && let Some(mesh_comp) = dyn_comps.get_mut("aurex.mesh_renderer")
    {
        mesh_comp.fields.remove("alpha_mode");
    }
    world_opaque.set_property(
        cube,
        "aurex.mesh_renderer",
        "albedo",
        PropertyValue::ColorRgba([0.85, 0.20, 0.20, 1.0]),
    )?;

    // 3. sRGB vs hardware-sRGB render target parity (no double-gamma or missing-gamma bug)
    let mut srgb_renderer = AurexGpuRenderer::from_device(
        Arc::new(renderer.device().clone()),
        Arc::new(renderer.queue().clone()),
        wgpu::TextureFormat::Rgba8UnormSrgb,
    )?;
    let (rgba_hw_srgb, _) = srgb_renderer.render_world_to_rgba(
        &world_opaque,
        None,
        &cam_level,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;
    let (rgba_sw_srgb, _) = renderer.render_world_to_rgba(
        &world_opaque,
        None,
        &cam_level,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;

    for ch in 0..3 {
        let diff = (i32::from(rgba_hw_srgb[center_idx + ch])
            - i32::from(rgba_sw_srgb[center_idx + ch]))
        .abs();
        assert!(
            diff <= 2,
            "Expected Rgba8Unorm and Rgba8UnormSrgb outputs to match within 2 LSB on channel {ch}, got {} vs {}",
            rgba_hw_srgb[center_idx + ch],
            rgba_sw_srgb[center_idx + ch]
        );
    }

    Ok(())
}

#[test]
fn headless_gpu_normal_matrix_non_uniform_mirrored_and_degenerate_scales() -> EngineResult<()> {
    let mut renderer = AurexGpuRenderer::new_headless()?;
    let width = 256_u32;
    let height = 256_u32;
    let aspect = (width as f32) / (height as f32);

    let mut camera = ViewportCamera {
        position: [0.0, 5.5, 4.5],
        yaw_deg: 0.0,
        pitch_deg: -50.0,
        orbit_target: [0.0, 0.0, 0.0],
        orbit_distance: 7.0,
        mode: CameraMode::FreeFly,
        projection: CameraProjection::default(),
    };
    camera.look_at([0.0, 0.0, 0.0]);

    let spawn_sun_above = |world: &mut AurexWorld| -> EngineResult<()> {
        let sun = world.spawn_named(
            "OverheadSun",
            Transform3D {
                position: [0.0, 12.0, 0.0],
                // Transform3D rotation_deg [-90, 0, 0] aims -Z straight down along -Y.
                rotation_deg: [-90.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            },
        );
        world.add_component(sun, "aurex.light")?;
        world.set_property(
            sun,
            "aurex.light",
            "kind",
            PropertyValue::Enum {
                selected: "directional".to_string(),
                variants: vec!["directional".to_string()],
            },
        )?;
        world.set_property(sun, "aurex.light", "intensity", PropertyValue::Float(4.0))?;
        Ok(())
    };

    // 1. Flattened ellipsoid (`scale = [10.0, 0.2, 1.0]`): at local 45-deg slope (nx=0.707, ny=0.707),
    // inverse-transpose keeps the world normal nearly straight +Y (cos ~ 0.9998) and orthogonal to
    // transformed tangents, whereas buggy `(model * n)` produces ~ (0.9998, 0.02, 0) and goes dark.
    let sphere_mesh = build_primitive_mesh(PrimitiveKind::Sphere);
    let sphere_r = sphere_mesh.bounding_max[1];
    let ellipsoid_tr = Transform3D {
        position: [0.0, 0.0, 0.0],
        rotation_deg: [0.0, 0.0, 0.0],
        scale: [10.0, 0.2, 1.0],
    };
    let local_n = glam::Vec3::new(0.5_f32.sqrt(), 0.5_f32.sqrt(), 0.0);
    let local_t = glam::Vec3::new(-0.5_f32.sqrt(), 0.5_f32.sqrt(), 0.0);
    let model = ellipsoid_tr.model_matrix();
    let normal_mat = compute_normal_matrix(model);
    let world_n = transform_world_normal(normal_mat, local_n);
    let world_t = model.transform_vector3(local_t).normalize();
    assert!(world_n.dot(world_t).abs() < 1.0e-5);
    assert!(world_n.y > 0.999);

    let sample_world = model.transform_point3(local_n * sphere_r);
    let ndc = camera.view_proj(aspect).project_point3(sample_world);
    let px = (((ndc.x * 0.5 + 0.5) * (width as f32)).round() as usize).min(width as usize - 1);
    let py = (((-ndc.y * 0.5 + 0.5) * (height as f32)).round() as usize).min(height as usize - 1);
    let sample_idx = (py * (width as usize) + px) * 4;

    let mut world_ellipsoid = AurexWorld::new();
    spawn_sun_above(&mut world_ellipsoid)?;
    let ellipsoid = world_ellipsoid.spawn_named("FlattenedEllipsoid", ellipsoid_tr);
    world_ellipsoid.add_component(ellipsoid, "aurex.mesh_renderer")?;
    world_ellipsoid.set_property(
        ellipsoid,
        "aurex.mesh_renderer",
        "primitive",
        PropertyValue::Enum {
            selected: "sphere".to_string(),
            variants: vec!["sphere".to_string()],
        },
    )?;
    world_ellipsoid.set_property(
        ellipsoid,
        "aurex.mesh_renderer",
        "albedo",
        PropertyValue::ColorRgba([0.85, 0.85, 0.85, 1.0]),
    )?;
    world_ellipsoid.set_property(
        ellipsoid,
        "aurex.mesh_renderer",
        "metallic",
        PropertyValue::Float(0.0),
    )?;
    world_ellipsoid.set_property(
        ellipsoid,
        "aurex.mesh_renderer",
        "roughness",
        PropertyValue::Float(0.85),
    )?;

    let (rgba_ellipsoid, _) = renderer.render_world_to_rgba(
        &world_ellipsoid,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;

    // Reference horizontal plane at the exact same Y height (true normal = (0, 1, 0))
    let mut world_plane = AurexWorld::new();
    spawn_sun_above(&mut world_plane)?;
    let ref_plane = world_plane.spawn_named(
        "RefPlane",
        Transform3D {
            position: [0.0, sample_world.y, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [24.0, 1.0, 24.0],
        },
    );
    world_plane.add_component(ref_plane, "aurex.mesh_renderer")?;
    world_plane.set_property(
        ref_plane,
        "aurex.mesh_renderer",
        "primitive",
        PropertyValue::Enum {
            selected: "plane".to_string(),
            variants: vec!["plane".to_string()],
        },
    )?;
    world_plane.set_property(
        ref_plane,
        "aurex.mesh_renderer",
        "albedo",
        PropertyValue::ColorRgba([0.85, 0.85, 0.85, 1.0]),
    )?;
    world_plane.set_property(
        ref_plane,
        "aurex.mesh_renderer",
        "metallic",
        PropertyValue::Float(0.0),
    )?;
    world_plane.set_property(
        ref_plane,
        "aurex.mesh_renderer",
        "roughness",
        PropertyValue::Float(0.85),
    )?;

    let (rgba_plane, _) = renderer.render_world_to_rgba(
        &world_plane,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;

    let lum = |buf: &[u8], idx: usize| -> f32 {
        0.2126 * f32::from(buf[idx])
            + 0.7152 * f32::from(buf[idx + 1])
            + 0.0722 * f32::from(buf[idx + 2])
    };
    let lum_ellipsoid = lum(&rgba_ellipsoid, sample_idx);
    let lum_plane = lum(&rgba_plane, sample_idx);
    assert!(
        lum_ellipsoid > 140.0,
        "Expected brightly lit flattened ellipsoid slope, got luminance {lum_ellipsoid}"
    );
    assert!(
        (lum_ellipsoid - lum_plane).abs() < 20.0,
        "Expected flattened ellipsoid slope ({lum_ellipsoid}) to match flat horizontal plane ({lum_plane})"
    );

    // 2. Mirrored negative scales (`[-1.0, 2.0, 1.0]` & `[-1.0, -2.0, 1.0]`) and degenerate zero scales
    let mut world_edge = AurexWorld::new();
    spawn_sun_above(&mut world_edge)?;
    for (name, pos, scale) in [
        ("MirroredOdd", [-2.2, 0.0, 0.0], [-1.0, 2.0, 1.0]),
        ("MirroredEven", [0.0, 0.0, 0.0], [-1.0, -2.0, 1.0]),
        ("CollapsedY", [2.2, 0.0, 0.0], [2.0, 0.0, 1.0]),
        ("CollapsedAll", [0.0, 1.5, -1.5], [0.0, 0.0, 0.0]),
    ] {
        let e = world_edge.spawn_named(
            name,
            Transform3D {
                position: pos,
                rotation_deg: [15.0, 25.0, 0.0],
                scale,
            },
        );
        world_edge.add_component(e, "aurex.mesh_renderer")?;
        world_edge.set_property(
            e,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: "cube".to_string(),
                variants: vec!["cube".to_string()],
            },
        )?;
        world_edge.set_property(
            e,
            "aurex.mesh_renderer",
            "albedo",
            PropertyValue::ColorRgba([0.75, 0.45, 0.25, 1.0]),
        )?;
    }

    let (rgba_edge, edge_stats) = renderer.render_world_to_rgba(
        &world_edge,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;
    assert_eq!(rgba_edge.len(), (width as usize) * (height as usize) * 4);
    assert!(edge_stats.draw_calls >= 1);
    assert!(rgba_edge.as_chunks::<4>().0.iter().all(|px| px[3] == 255));

    Ok(())
}

fn shifted_mesh(mut mesh: aurex_assets::MeshData, dx: f32) -> aurex_assets::MeshData {
    for p in &mut mesh.positions {
        p[0] += dx;
    }
    mesh.bounding_min[0] += dx;
    mesh.bounding_max[0] += dx;
    mesh
}

#[test]
fn gpu_mesh_deduplication_typed_handles_and_lru_eviction() -> EngineResult<()> {
    let mut renderer = AurexGpuRenderer::new_headless()?;

    // 1. Primitive keys map to stable typed MeshHandle without duplicate uploads
    let cube_h_a = renderer
        .ensure_primitive_mesh(PrimitiveKind::Cube, usize::MAX)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("failed to upload cube"))?;
    let cube_mesh = build_primitive_mesh(PrimitiveKind::Cube);
    let cube_h_b = renderer
        .ensure_mesh_handle("primitive:cube", &cube_mesh, usize::MAX)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("failed to lookup cube handle"))?;
    assert_eq!(cube_h_a, cube_h_b);
    assert_eq!(
        renderer.mesh_handle_for_key("primitive:cube"),
        Some(cube_h_a)
    );

    // AssetId handle interning uses typed IDs directly
    let asset_id = AssetId::new();
    let asset_mesh = shifted_mesh(build_primitive_mesh(PrimitiveKind::Plane), 3.0);
    let asset_h = renderer
        .ensure_asset_mesh(asset_id, &asset_mesh, usize::MAX)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("failed to upload asset mesh"))?;
    assert!(renderer.is_gpu_mesh_resident(asset_h));
    assert_ne!(asset_h, cube_h_a);

    // Zero unconditional CPU mesh cache duplication
    let stats_after_upload = renderer.mesh_cache_stats();
    assert_eq!(stats_after_upload.cpu_mesh_count, 0);
    assert_eq!(stats_after_upload.cpu_ram_bytes, 0);

    // 2. Content deduplication across distinct keys shares one GPU buffer at zero extra upload cost
    let base_sphere = build_primitive_mesh(PrimitiveKind::Sphere);
    let dup_h1 = renderer
        .ensure_mesh_handle("dup_sphere_1", &base_sphere, usize::MAX)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("dup_sphere_1 failed"))?;
    let stats_one = renderer.mesh_cache_stats();

    renderer.reset_frame_upload_budget();
    // Budget 0 still succeeds because identical geometry deduplicates to the live GPU buffer
    let dup_h2 = renderer
        .ensure_mesh_handle("dup_sphere_2", &base_sphere, 0)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("dup_sphere_2 dedup failed"))?;
    assert_ne!(dup_h1, dup_h2);
    let stats_two = renderer.mesh_cache_stats();
    assert_eq!(stats_two.gpu_mesh_count, stats_one.gpu_mesh_count + 1);
    assert_eq!(
        stats_two.gpu_unique_buffer_count,
        stats_one.gpu_unique_buffer_count
    );
    assert_eq!(stats_two.gpu_vram_bytes, stats_one.gpu_vram_bytes);
    assert!(stats_two.deduplicated_uploads > stats_one.deduplicated_uploads);

    // 3. LRU eviction respects budget, preserves MRU entries, and frees shared buffers when refcount hits 0
    let mx = shifted_mesh(build_primitive_mesh(PrimitiveKind::Cylinder), 10.0);
    let my = shifted_mesh(build_primitive_mesh(PrimitiveKind::Cylinder), 20.0);
    let mz = shifted_mesh(build_primitive_mesh(PrimitiveKind::Cylinder), 30.0);
    let mw = shifted_mesh(build_primitive_mesh(PrimitiveKind::Cylinder), 40.0);

    // Clear prior entries down to 0 first to test clean eviction accounting
    renderer.set_gpu_mesh_cache_budget(0);
    assert_eq!(renderer.mesh_cache_stats().gpu_vram_bytes, 0);
    assert_eq!(renderer.mesh_cache_stats().gpu_unique_buffer_count, 0);
    assert!(!renderer.is_gpu_mesh_resident(dup_h1));
    assert!(!renderer.is_gpu_mesh_resident(dup_h2));

    let hx = renderer
        .ensure_mesh_handle("evict_x", &mx, usize::MAX)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("evict_x failed"))?;
    let mesh_bytes = renderer
        .gpu_mesh_entry(hx)
        .map(|e| e.byte_size)
        .unwrap_or(0);
    assert!(mesh_bytes > 0);

    // Room for exactly two cylinders
    renderer.set_gpu_mesh_cache_budget(mesh_bytes * 2);
    let hy = renderer
        .ensure_mesh_handle("evict_y", &my, usize::MAX)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("evict_y failed"))?;
    assert!(renderer.is_gpu_mesh_resident(hx));
    assert!(renderer.is_gpu_mesh_resident(hy));

    // Inserting hz evicts hx (LRU)
    let hz = renderer
        .ensure_mesh_handle("evict_z", &mz, usize::MAX)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("evict_z failed"))?;
    assert!(!renderer.is_gpu_mesh_resident(hx));
    assert!(renderer.is_gpu_mesh_resident(hy));
    assert!(renderer.is_gpu_mesh_resident(hz));
    assert!(renderer.mesh_cache_stats().gpu_vram_bytes <= mesh_bytes * 2);

    // Touch hy to make it MRU; hz becomes LRU
    let hy_again = renderer
        .ensure_mesh_handle("evict_y", &my, 0)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("touch hy failed"))?;
    assert_eq!(hy, hy_again);

    // Inserting hw must evict hz (LRU) and retain hy
    let hw = renderer
        .ensure_mesh_handle("evict_w", &mw, usize::MAX)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("evict_w failed"))?;
    assert!(!renderer.is_gpu_mesh_resident(hz));
    assert!(renderer.is_gpu_mesh_resident(hy));
    assert!(renderer.is_gpu_mesh_resident(hw));

    // Re-uploading evict_x preserves its original typed MeshHandle
    let hx_reloaded = renderer
        .ensure_mesh_handle("evict_x", &mx, usize::MAX)
        .ok_or_else(|| aurex_core::EngineError::invalid_input("reload hx failed"))?;
    assert_eq!(hx_reloaded, hx);
    assert!(renderer.is_gpu_mesh_resident(hx));

    Ok(())
}

#[test]
fn wireframe_avoids_unbounded_cpu_cache_and_bounds_fallback_lru() -> EngineResult<()> {
    let mut world = AurexWorld::new();
    for (name, pos, prim) in [
        ("WireSphere", [-2.0, 0.0, 0.0], "sphere"),
        ("WireCylinder", [0.0, 0.0, 0.0], "cylinder"),
        ("WireCapsule", [2.0, 0.0, 0.0], "capsule"),
    ] {
        let e = world.spawn_named(
            name,
            Transform3D {
                position: pos,
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            },
        );
        world.add_component(e, "aurex.mesh_renderer")?;
        world.set_property(
            e,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: prim.to_string(),
                variants: vec![prim.to_string()],
            },
        )?;
    }

    let mut camera = ViewportCamera {
        position: [0.0, 1.8, 6.5],
        yaw_deg: 0.0,
        pitch_deg: -12.0,
        orbit_target: [0.0, 0.0, 0.0],
        orbit_distance: 6.5,
        mode: CameraMode::FreeFly,
        projection: CameraProjection::default(),
    };
    camera.look_at([0.0, 0.0, 0.0]);

    // 1. Hardware wireframe path (when adapter supports POLYGON_MODE_LINE): zero CPU mesh cache
    let mut hw_renderer = AurexGpuRenderer::new_headless()?;
    let (wire_rgba, _) = hw_renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Wireframe,
        &[],
        None,
        160,
        120,
    )?;
    assert_eq!(wire_rgba.len(), 160 * 120 * 4);
    let hw_stats = hw_renderer.mesh_cache_stats();
    if hw_stats.hardware_wireframe_pipeline {
        assert_eq!(hw_stats.cpu_mesh_count, 0);
        assert_eq!(hw_stats.cpu_ram_bytes, 0);
    }

    // 2. Software fallback path (device without POLYGON_MODE_LINE): bounded CPU LRU cache only in Wireframe
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        ..Default::default()
    }))
    .map_err(|e| {
        aurex_core::EngineError::new(aurex_core::ErrorCode::RenderFailure, e.to_string())
    })?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).map_err(
            |e| aurex_core::EngineError::new(aurex_core::ErrorCode::RenderFailure, e.to_string()),
        )?;

    let mut sw_renderer = AurexGpuRenderer::from_device(
        Arc::new(device),
        Arc::new(queue),
        wgpu::TextureFormat::Rgba8Unorm,
    )?;
    let sphere_bytes = build_primitive_mesh(PrimitiveKind::Sphere).approx_byte_size();
    sw_renderer.set_cpu_mesh_cache_budget(sphere_bytes);

    // Lit rendering never populates cpu_mesh_cache
    let _ = sw_renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        160,
        120,
    )?;
    let lit_stats = sw_renderer.mesh_cache_stats();
    assert!(!lit_stats.hardware_wireframe_pipeline);
    assert_eq!(lit_stats.cpu_mesh_count, 0);
    assert_eq!(lit_stats.cpu_ram_bytes, 0);

    // Wireframe rendering populates cpu_mesh_cache lazily and enforces LRU eviction under budget
    let (sw_wire_rgba, _) = sw_renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Wireframe,
        &[],
        None,
        160,
        120,
    )?;
    assert_eq!(sw_wire_rgba.len(), 160 * 120 * 4);
    let sw_wire_stats = sw_renderer.mesh_cache_stats();
    assert!(sw_wire_stats.cpu_evictions >= 2);
    assert!(sw_wire_stats.cpu_mesh_count <= 1);

    sw_renderer.clear_cpu_mesh_cache();
    let cleared = sw_renderer.mesh_cache_stats();
    assert_eq!(cleared.cpu_mesh_count, 0);
    assert_eq!(cleared.cpu_ram_bytes, 0);

    Ok(())
}

#[test]
fn cached_world_matrix_uploads_and_aabb_frustum_culling() -> EngineResult<()> {
    let mut renderer = AurexGpuRenderer::new_headless()?;
    let mut world = AurexWorld::new();

    let spawn_prim = |world: &mut AurexWorld,
                      name: &str,
                      transform: Transform3D,
                      prim: &str|
     -> EngineResult<aurex_core::EntityUuid> {
        let id = world.spawn_named(name, transform);
        world.add_component(id, "aurex.mesh_renderer")?;
        world.set_property(
            id,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: prim.to_string(),
                variants: vec![prim.to_string()],
            },
        )?;
        Ok(id)
    };

    // 1. Visible 3-level hierarchy (ParentRig -> ChildArm -> VisibleCube)
    let parent_rig = world.spawn_named(
        "ParentRig",
        Transform3D {
            position: [-1.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
    );
    let child_arm = world.spawn_named(
        "ChildArm",
        Transform3D {
            position: [0.5, 0.5, 0.0],
            rotation_deg: [0.0, 15.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
    );
    let visible_cube = spawn_prim(
        &mut world,
        "VisibleCube",
        Transform3D {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.2, 1.2, 1.2],
        },
        "cube",
    )?;
    world.set_parent(child_arm, Some(parent_rig))?;
    world.set_parent(visible_cube, Some(child_arm))?;

    // 2. Second visible mesh in front of camera
    let _inside_sphere = spawn_prim(
        &mut world,
        "InsideSphere",
        Transform3D {
            position: [1.5, 0.5, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.2, 1.2, 1.2],
        },
        "sphere",
    )?;

    // 3. Four off-frustum meshes (behind camera, far left, above top, and child under off-screen parent)
    let _behind = spawn_prim(
        &mut world,
        "BehindCam",
        Transform3D::from_translation(0.0, 0.0, 40.0),
        "cube",
    )?;
    let _far_left = spawn_prim(
        &mut world,
        "FarLeft",
        Transform3D::from_translation(-80.0, 0.0, -5.0),
        "cube",
    )?;
    let _above_top = spawn_prim(
        &mut world,
        "AboveTop",
        Transform3D::from_translation(0.0, 80.0, -5.0),
        "cube",
    )?;
    let offscreen_parent = world.spawn_named(
        "OffscreenParent",
        Transform3D::from_translation(95.0, 0.0, 0.0),
    );
    let offscreen_child = spawn_prim(
        &mut world,
        "OffscreenChild",
        Transform3D::from_translation(0.0, 0.0, 0.0),
        "cone",
    )?;
    world.set_parent(offscreen_child, Some(offscreen_parent))?;

    // Verify transform_aabb center/extent math matches rotated bounding box and rejects non-finite AABBs
    let rotated = glam::Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4);
    let (rmin, rmax) = transform_aabb([-0.5, -0.5, -0.5], [0.5, 0.5, 0.5], rotated);
    let expected_half = 0.5_f32 * std::f32::consts::SQRT_2;
    assert!((rmax[0] - expected_half).abs() < 1e-4);
    assert!((rmin[0] + expected_half).abs() < 1e-4);

    let mut camera = ViewportCamera {
        position: [0.0, 1.5, 8.0],
        yaw_deg: 0.0,
        pitch_deg: -10.0,
        orbit_target: [0.0, 0.0, 0.0],
        orbit_distance: 8.0,
        mode: CameraMode::FreeFly,
        projection: CameraProjection::default(),
    };
    camera.look_at([0.0, 0.5, 0.0]);
    let frustum = Frustum::from_view_proj(camera.view_proj(16.0 / 9.0));
    assert!(!frustum.intersects_aabb([f32::NAN, 0.0, 0.0], [1.0, 1.0, 1.0]));

    // Frame 1: 2 visible, 4 culled before instance buffer upload
    let (_, stats_1) = renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        160,
        90,
    )?;
    assert_eq!(stats_1.culled_objects, 4);
    assert_eq!(stats_1.instances_drawn, 2);

    let up_1 = renderer.instance_upload_stats();
    assert_eq!(up_1.last_instance_count, 2);
    assert_eq!(up_1.total_uploads, 1);
    assert!(up_1.last_uploaded_bytes > 0);

    let tc_1 = renderer.transform_cache_stats();
    assert_eq!(tc_1.normal_matrix_recomputes, 2);
    assert!(tc_1.euler_recomputes >= 6);

    // Frame 2: unchanged scene & camera -> zero Euler/world/normal recomputes and skipped instance upload
    let (_, stats_2) = renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        160,
        90,
    )?;
    assert_eq!(stats_2.culled_objects, 4);
    assert_eq!(stats_2.instances_drawn, 2);

    let up_2 = renderer.instance_upload_stats();
    assert_eq!(up_2.total_uploads, 1);
    assert_eq!(up_2.skipped_unchanged_uploads, 1);
    assert_eq!(up_2.last_uploaded_bytes, 0);

    let tc_2 = renderer.transform_cache_stats();
    assert_eq!(tc_2.euler_recomputes, tc_1.euler_recomputes);
    assert_eq!(tc_2.world_matrix_recomputes, tc_1.world_matrix_recomputes);
    assert_eq!(tc_2.normal_matrix_recomputes, tc_1.normal_matrix_recomputes);

    // Frame 3: rotate only ParentRig -> only 1 Euler recompute, 3 hierarchy world-matrix updates, new upload
    if let Some(rig_ent) = world.identities.get_entity(parent_rig)
        && let Some(mut tr) = world.world.get_mut::<Transform3D>(rig_ent)
    {
        tr.rotation_deg = [0.0, 45.0, 0.0];
    }
    let (_, stats_3) = renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        160,
        90,
    )?;
    assert_eq!(stats_3.culled_objects, 4);
    assert_eq!(stats_3.instances_drawn, 2);

    let tc_3 = renderer.transform_cache_stats();
    assert_eq!(tc_3.euler_recomputes, tc_2.euler_recomputes + 1);
    assert_eq!(
        tc_3.world_matrix_recomputes,
        tc_2.world_matrix_recomputes + 3
    );
    assert_eq!(
        tc_3.normal_matrix_recomputes,
        tc_2.normal_matrix_recomputes + 1
    );

    let up_3 = renderer.instance_upload_stats();
    assert_eq!(up_3.total_uploads, 2);
    assert!(up_3.last_uploaded_bytes > 0);

    // Frame 4: aim camera straight up above all geometry so all 6 meshes are culled -> zero instances uploaded
    let away_cam = ViewportCamera {
        position: [0.0, 200.0, 0.0],
        yaw_deg: 0.0,
        pitch_deg: 89.5,
        orbit_target: [0.0, 250.0, 0.0],
        orbit_distance: 50.0,
        mode: CameraMode::FreeFly,
        projection: CameraProjection::default(),
    };
    let (_, stats_4) = renderer.render_world_to_rgba(
        &world,
        None,
        &away_cam,
        RenderMode::Lit,
        &[],
        None,
        160,
        90,
    )?;
    assert_eq!(stats_4.culled_objects, 6);
    assert_eq!(stats_4.instances_drawn, 0);

    let up_4 = renderer.instance_upload_stats();
    assert_eq!(up_4.last_instance_count, 0);
    assert_eq!(up_4.last_uploaded_bytes, 0);

    Ok(())
}

#[test]
fn headless_gpu_three_cascade_shadow_rendering_and_cascade_coverage() -> EngineResult<()> {
    assert_eq!(SHADOW_CASCADE_COUNT, 3);
    let mut renderer = AurexGpuRenderer::new_headless()?;
    let width = 320_u32;
    let height = 180_u32;
    let aspect = (width as f32) / (height as f32);

    let mut world = AurexWorld::new();

    // Angled directional sun casting shadows toward -X on the XZ ground plane.
    let sun = world.spawn_named(
        "CsmSun",
        Transform3D {
            position: [0.0, 20.0, 0.0],
            rotation_deg: [-60.0, 90.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
    );
    world.add_component(sun, "aurex.light")?;
    world.set_property(
        sun,
        "aurex.light",
        "kind",
        PropertyValue::Enum {
            selected: "directional".to_string(),
            variants: vec!["directional".to_string()],
        },
    )?;
    world.set_property(sun, "aurex.light", "intensity", PropertyValue::Float(4.5))?;

    // Large matte ground plane spanning all 3 cascades.
    let ground = world.spawn_named(
        "CsmGround",
        Transform3D {
            position: [0.0, 0.0, -50.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [80.0, 1.0, 160.0],
        },
    );
    world.add_component(ground, "aurex.mesh_renderer")?;
    world.set_property(
        ground,
        "aurex.mesh_renderer",
        "primitive",
        PropertyValue::Enum {
            selected: "plane".to_string(),
            variants: vec!["plane".to_string()],
        },
    )?;
    world.set_property(
        ground,
        "aurex.mesh_renderer",
        "albedo",
        PropertyValue::ColorRgba([0.82, 0.82, 0.82, 1.0]),
    )?;
    world.set_property(
        ground,
        "aurex.mesh_renderer",
        "roughness",
        PropertyValue::Float(0.95),
    )?;
    world.set_property(
        ground,
        "aurex.mesh_renderer",
        "metallic",
        PropertyValue::Float(0.0),
    )?;

    // Place 3 staggered shadow-casting pillars across Cascade 0, Cascade 1, and Cascade 2.
    let pillar_specs: [(f32, f32, [f32; 3], f32, f32); 3] = [
        (-3.0, 3.5, [1.5, 5.0, 2.5], -4.8, -1.0),
        (0.0, -12.5, [2.0, 6.0, 3.0], -2.2, 3.5),
        (7.0, -48.5, [3.0, 10.0, 10.0], 3.2, 11.5),
    ];
    for (idx, &(px, pz, scale, _, _)) in pillar_specs.iter().enumerate() {
        let pillar = world.spawn_named(
            format!("Pillar_{idx}"),
            Transform3D {
                position: [px, scale[1] * 0.5, pz],
                rotation_deg: [0.0, 0.0, 0.0],
                scale,
            },
        );
        world.add_component(pillar, "aurex.mesh_renderer")?;
        world.set_property(
            pillar,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: "cube".to_string(),
                variants: vec!["cube".to_string()],
            },
        )?;
        world.set_property(
            pillar,
            "aurex.mesh_renderer",
            "albedo",
            PropertyValue::ColorRgba([0.55, 0.55, 0.60, 1.0]),
        )?;
    }

    let mut camera = ViewportCamera {
        position: [0.0, 6.0, 12.0],
        yaw_deg: 0.0,
        pitch_deg: -7.0,
        orbit_target: [0.0, 0.0, -35.0],
        orbit_distance: 48.0,
        mode: CameraMode::FreeFly,
        projection: CameraProjection::default(),
    };
    camera.look_at([0.0, 0.0, -35.0]);

    // Verify each pillar's shadow region lands inside its expected cascade split depth.
    let cam_pos = camera.effective_position();
    let cam_fwd = camera.forward();
    let csm =
        compute_cascaded_shadow_matrices(&camera, aspect, glam::Vec3::new(-0.5, -0.866, 0.0), 2048);
    let d0 = (glam::Vec3::new(pillar_specs[0].3, 0.0, pillar_specs[0].1) - cam_pos).dot(cam_fwd);
    let d1 = (glam::Vec3::new(pillar_specs[1].3, 0.0, pillar_specs[1].1) - cam_pos).dot(cam_fwd);
    let d2 = (glam::Vec3::new(pillar_specs[2].3, 0.0, pillar_specs[2].1) - cam_pos).dot(cam_fwd);
    assert!(
        d0 < csm.split_distances[0],
        "d0={d0}, s0={}",
        csm.split_distances[0]
    );
    assert!(
        d1 > csm.split_distances[0] && d1 < csm.split_distances[1],
        "d1={d1}, splits={:?}",
        csm.split_distances
    );
    assert!(
        d2 > csm.split_distances[1] && d2 < csm.split_distances[2],
        "d2={d2}, splits={:?}",
        csm.split_distances
    );

    let (rgba, stats) = renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;
    assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    assert!(stats.instances_drawn >= 4);

    let sample_lum = |world_pt: glam::Vec3| -> f32 {
        let ndc = camera.view_proj(aspect).project_point3(world_pt);
        assert!(
            ndc.x.abs() < 0.95 && ndc.y.abs() < 0.95,
            "sample point {world_pt:?} projected outside viewport: {ndc:?}"
        );
        let px = (((ndc.x * 0.5 + 0.5) * (width as f32)).round() as usize).min(width as usize - 1);
        let py =
            (((-ndc.y * 0.5 + 0.5) * (height as f32)).round() as usize).min(height as usize - 1);
        let idx = (py * (width as usize) + px) * 4;
        0.2126 * f32::from(rgba[idx])
            + 0.7152 * f32::from(rgba[idx + 1])
            + 0.0722 * f32::from(rgba[idx + 2])
    };

    // In all 3 cascades, ground in shadow (-X of pillar) must be clearly darker than sunlit ground (+X).
    for (cascade_idx, &(_, pz, _, shadow_x, lit_x)) in pillar_specs.iter().enumerate() {
        let lum_shadow = sample_lum(glam::Vec3::new(shadow_x, 0.0, pz));
        let lum_lit = sample_lum(glam::Vec3::new(lit_x, 0.0, pz));
        assert!(
            lum_lit > lum_shadow + 20.0,
            "cascade {cascade_idx} at z={pz}: expected sunlit lum ({lum_lit}) > shadowed lum ({lum_shadow}) + 20"
        );
    }

    Ok(())
}

#[test]
fn headless_gpu_pbr_metallic_roughness_sweep_and_golden_pixel_ranges() -> EngineResult<()> {
    let mut renderer = AurexGpuRenderer::new_headless()?;
    assert_eq!(renderer.tone_map_mode(), ToneMapMode::AgX);
    assert!((renderer.exposure() - 1.0).abs() < 1.0e-6);

    let width = 320_u32;
    let height = 180_u32;
    let aspect = (width as f32) / (height as f32);

    let mut world = AurexWorld::new();
    let sun = world.spawn_named(
        "PbrSweepSun",
        Transform3D {
            position: [0.0, 12.0, 6.0],
            rotation_deg: [-48.0, 18.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
    );
    world.add_component(sun, "aurex.light")?;
    world.set_property(
        sun,
        "aurex.light",
        "kind",
        PropertyValue::Enum {
            selected: "directional".to_string(),
            variants: vec!["directional".to_string()],
        },
    )?;
    world.set_property(sun, "aurex.light", "intensity", PropertyValue::Float(3.8))?;

    // 4 physical sweep spheres + 1 poisoned NaN/Inf material cube
    let samples = [
        (
            "MatteDielectric",
            [-3.0, 0.0, 0.0],
            [0.85, 0.85, 0.85, 1.0],
            0.0_f64,
            0.90_f64,
        ),
        (
            "GlossyDielectric",
            [-1.0, 0.0, 0.0],
            [0.85, 0.85, 0.85, 1.0],
            0.0,
            0.12,
        ),
        (
            "SmoothGold",
            [1.0, 0.0, 0.0],
            [0.95, 0.78, 0.35, 1.0],
            1.0,
            0.10,
        ),
        (
            "RoughChrome",
            [3.0, 0.0, 0.0],
            [0.95, 0.95, 0.95, 1.0],
            1.0,
            0.92,
        ),
        (
            "PoisonGuard",
            [0.0, -2.0, 0.0],
            [f32::NAN, 0.65, f32::INFINITY, 1.0],
            f64::NAN,
            -3.0,
        ),
    ];

    for (name, pos, albedo, metallic, roughness) in samples {
        let e = world.spawn_named(
            name,
            Transform3D {
                position: pos,
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.35, 1.35, 1.35],
            },
        );
        world.add_component(e, "aurex.mesh_renderer")?;
        world.set_property(
            e,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: "sphere".to_string(),
                variants: vec!["sphere".to_string()],
            },
        )?;
        world.set_property(
            e,
            "aurex.mesh_renderer",
            "albedo",
            PropertyValue::ColorRgba(albedo),
        )?;
        world.set_property(
            e,
            "aurex.mesh_renderer",
            "metallic",
            PropertyValue::Float(metallic),
        )?;
        world.set_property(
            e,
            "aurex.mesh_renderer",
            "roughness",
            PropertyValue::Float(roughness),
        )?;
    }

    let mut camera = ViewportCamera {
        position: [0.0, 0.4, 7.2],
        yaw_deg: 0.0,
        pitch_deg: -6.0,
        orbit_target: [0.0, -0.4, 0.0],
        orbit_distance: 7.2,
        mode: CameraMode::FreeFly,
        projection: CameraProjection::default(),
    };
    camera.look_at([0.0, -0.4, 0.0]);

    let (rgba, stats) = renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;
    assert_eq!(stats.instances_drawn, 5);

    let sample_rgba = |world_pt: glam::Vec3| -> [u8; 4] {
        let ndc = camera.view_proj(aspect).project_point3(world_pt);
        let px = (((ndc.x * 0.5 + 0.5) * (width as f32)).round() as usize).min(width as usize - 1);
        let py =
            (((-ndc.y * 0.5 + 0.5) * (height as f32)).round() as usize).min(height as usize - 1);
        let idx = (py * (width as usize) + px) * 4;
        [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
    };
    let lum = |c: [u8; 4]| -> f32 {
        0.2126 * f32::from(c[0]) + 0.7152 * f32::from(c[1]) + 0.0722 * f32::from(c[2])
    };

    // Sample lit face of each sphere slightly toward camera (+Z) and sun (+Y)
    let px_matte = sample_rgba(glam::Vec3::new(-3.0, 0.25, 0.55));
    let px_glossy = sample_rgba(glam::Vec3::new(-1.0, 0.25, 0.55));
    let px_gold = sample_rgba(glam::Vec3::new(1.0, 0.25, 0.55));
    let px_rough_metal = sample_rgba(glam::Vec3::new(3.0, 0.25, 0.55));
    let px_poison = sample_rgba(glam::Vec3::new(0.0, -1.75, 0.55));

    // Golden pixel ranges: physically lit diffuse, warm metallic tint, multi-scatter rough chrome energy, and NaN guard
    let lum_matte = lum(px_matte);
    let lum_glossy = lum(px_glossy);
    let lum_rough_metal = lum(px_rough_metal);
    assert!(
        (110.0..=245.0).contains(&lum_matte),
        "Matte dielectric luminance outside golden range [110, 245]: {lum_matte} ({px_matte:?})"
    );
    assert!(
        (100.0..=250.0).contains(&lum_glossy),
        "Glossy dielectric luminance outside golden range [100, 250]: {lum_glossy} ({px_glossy:?})"
    );
    assert!(
        px_gold[0] > px_gold[1] && px_gold[1] > px_gold[2] + 35,
        "Smooth gold must preserve warm metallic hue (R > G > B): {px_gold:?}"
    );
    assert!(
        (95.0..=245.0).contains(&lum_rough_metal),
        "Multi-scatter rough chrome must preserve reflected energy [95, 245]: {lum_rough_metal} ({px_rough_metal:?})"
    );
    assert_eq!(px_poison[3], 255);
    assert!(
        px_poison[1] > 40,
        "NaN/Inf guarded material must still render clean valid green channel: {px_poison:?}"
    );

    Ok(())
}

#[test]
fn headless_gpu_agx_vs_aces_tonemap_highlight_rolloff_and_exposure() -> EngineResult<()> {
    let mut renderer = AurexGpuRenderer::new_headless()?;
    let width = 256_u32;
    let height = 160_u32;
    let aspect = (width as f32) / (height as f32);

    let mut world = AurexWorld::new();
    let sun = world.spawn_named(
        "HdrSun",
        Transform3D {
            position: [0.0, 10.0, 5.0],
            rotation_deg: [-40.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
    );
    world.add_component(sun, "aurex.light")?;
    world.set_property(
        sun,
        "aurex.light",
        "kind",
        PropertyValue::Enum {
            selected: "directional".to_string(),
            variants: vec!["directional".to_string()],
        },
    )?;
    world.set_property(sun, "aurex.light", "intensity", PropertyValue::Float(6.0))?;

    // Neutral gray, intense HDR red, and intense HDR blue spheres
    let specs = [
        (
            "NeutralMid",
            [-2.2, 0.0, 0.0],
            [0.55, 0.55, 0.55, 1.0],
            0.0_f64,
        ),
        ("HdrRed", [0.0, 0.0, 0.0], [0.95, 0.20, 0.12, 1.0], 10.0),
        ("HdrBlue", [2.2, 0.0, 0.0], [0.15, 0.28, 0.95, 1.0], 12.0),
    ];
    for (name, pos, albedo, emissive) in specs {
        let e = world.spawn_named(
            name,
            Transform3D {
                position: pos,
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.4, 1.4, 1.4],
            },
        );
        world.add_component(e, "aurex.mesh_renderer")?;
        world.set_property(
            e,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: "sphere".to_string(),
                variants: vec!["sphere".to_string()],
            },
        )?;
        world.set_property(
            e,
            "aurex.mesh_renderer",
            "albedo",
            PropertyValue::ColorRgba(albedo),
        )?;
        world.set_property(
            e,
            "aurex.mesh_renderer",
            "emissive",
            PropertyValue::Float(emissive),
        )?;
    }

    let mut camera = ViewportCamera {
        position: [0.0, 0.2, 5.8],
        yaw_deg: 0.0,
        pitch_deg: -2.0,
        orbit_target: [0.0, 0.0, 0.0],
        orbit_distance: 5.8,
        mode: CameraMode::FreeFly,
        projection: CameraProjection::default(),
    };
    camera.look_at([0.0, 0.0, 0.0]);

    let sample_at = |buf: &[u8], world_pt: glam::Vec3| -> [u8; 4] {
        let ndc = camera.view_proj(aspect).project_point3(world_pt);
        let px = (((ndc.x * 0.5 + 0.5) * (width as f32)).round() as usize).min(width as usize - 1);
        let py =
            (((-ndc.y * 0.5 + 0.5) * (height as f32)).round() as usize).min(height as usize - 1);
        let idx = (py * (width as usize) + px) * 4;
        [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
    };
    let lum = |c: [u8; 4]| -> f32 {
        0.2126 * f32::from(c[0]) + 0.7152 * f32::from(c[1]) + 0.0722 * f32::from(c[2])
    };

    renderer.set_tone_map_mode(ToneMapMode::AgX);
    renderer.set_exposure(1.0);
    let (agx_1, _) = renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;

    renderer.set_exposure(2.2);
    let (agx_hi, _) = renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;

    renderer.set_exposure(0.4);
    let (agx_lo, _) = renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;

    renderer.set_tone_map_mode(ToneMapMode::AcesFilmic);
    renderer.set_exposure(1.0);
    let (aces_1, _) = renderer.render_world_to_rgba(
        &world,
        None,
        &camera,
        RenderMode::Lit,
        &[],
        None,
        width,
        height,
    )?;

    let pt_gray = glam::Vec3::new(-2.2, 0.15, 0.55);
    let pt_red = glam::Vec3::new(0.0, 0.15, 0.55);
    let pt_blue = glam::Vec3::new(2.2, 0.15, 0.55);

    let g_lo = lum(sample_at(&agx_lo, pt_gray));
    let g_1 = lum(sample_at(&agx_1, pt_gray));
    let g_hi = lum(sample_at(&agx_hi, pt_gray));
    assert!(
        g_lo < g_1 && g_1 < g_hi,
        "AgX exposure must raise midtone luminance monotonically: lo={g_lo}, mid={g_1}, hi={g_hi}"
    );

    // Highlight desaturation & hue preservation on HDR primaries under AgX
    let px_agx_red = sample_at(&agx_1, pt_red);
    let px_agx_blue = sample_at(&agx_1, pt_blue);
    assert!(
        px_agx_red[0] > px_agx_red[1] && px_agx_red[1] > 80 && px_agx_red[2] > 60,
        "AgX HDR red should roll off smoothly toward white without clipping minor channels: {px_agx_red:?}"
    );
    assert!(
        px_agx_blue[2] > px_agx_blue[1] && px_agx_blue[0] > 70 && px_agx_blue[1] > 80,
        "AgX HDR blue should roll off smoothly toward white while keeping blue dominant: {px_agx_blue:?}"
    );

    // AgX and ACES Filmic produce distinct tone-mapped pixel values on the same HDR scene
    let px_aces_red = sample_at(&aces_1, pt_red);
    let px_aces_gray = sample_at(&aces_1, pt_gray);
    assert_ne!(px_agx_red, px_aces_red);
    assert_ne!(sample_at(&agx_1, pt_gray), px_aces_gray);

    // Verify CPU reference apply_tonemap matches expected ordering
    let cpu_agx = apply_tonemap([0.1, 0.2, 8.0], ToneMapMode::AgX, 1.0);
    let cpu_aces = apply_tonemap([0.1, 0.2, 8.0], ToneMapMode::AcesFilmic, 1.0);
    assert_eq!(cpu_agx, agx_tonemap([0.1, 0.2, 8.0]));
    assert_eq!(cpu_aces, aces_filmic_tonemap([0.1, 0.2, 8.0]));

    Ok(())
}

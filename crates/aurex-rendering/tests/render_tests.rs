#![forbid(unsafe_code)]

use aurex_core::EngineResult;
use aurex_ecs::{AurexWorld, PropertyValue, Transform3D};
use aurex_rendering::{
    AurexGpuRenderer, CameraMode, CameraProjection, Frustum, GizmoMode, MaterialConnection,
    MaterialGraph, MaterialNode, MaterialNodeKind, MeshLodSelector, ParticleEmitterConfig,
    ParticleSystemRuntime, PrimitiveKind, RenderMode, ViewportCamera, build_gizmo_lines,
    build_grid_lines, build_primitive_mesh, ray_aabb_intersect,
};
use std::collections::HashSet;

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

#![forbid(unsafe_code)]

use std::error::Error;

use aurex_core::ChunkCoord;
use aurex_world::{
    NavigationEngine, RoadSpline, TerrainBrush, TerrainBrushKind, TerrainChunk, TerrainEngine,
    WaterVolume, WorldGenGraph, WorldGenNode, WorldGenNodeKind,
};

#[test]
fn terrain_sculpt_paint_and_voxel_dig() -> Result<(), Box<dyn Error>> {
    let mut engine = TerrainEngine::new();
    let origin = ChunkCoord::new(0, 0);
    engine.ensure_chunk(origin);

    // Raise peak at (16, 16)
    let raise_brush = TerrainBrush {
        kind: TerrainBrushKind::Raise,
        radius: 5.0,
        strength: 8.0,
        target_height: 0.0,
        material_channel: 0,
        falloff: 0.6,
    };
    let raised = engine.apply_brush([16.0, 0.0, 16.0], &raise_brush)?;
    assert!(raised > 0);
    let peak_h = engine.sample_height(16.0, 16.0);
    assert!((peak_h - 8.0).abs() < 0.01);

    // Bilinear interpolation between (16, 16) and outer sample
    let edge_h = engine.sample_height(20.5, 16.0);
    assert!(edge_h < peak_h);

    // Lower a depression
    let lower_brush = TerrainBrush {
        kind: TerrainBrushKind::Lower,
        radius: 2.0,
        strength: 3.0,
        ..TerrainBrush::default()
    };
    engine.apply_brush([16.0, 0.0, 16.0], &lower_brush)?;
    assert!(engine.sample_height(16.0, 16.0) < peak_h);

    // Smooth around peak
    let smooth_brush = TerrainBrush {
        kind: TerrainBrushKind::Smooth,
        radius: 4.0,
        strength: 0.5,
        ..TerrainBrush::default()
    };
    let smoothed = engine.apply_brush([16.0, 0.0, 16.0], &smooth_brush)?;
    assert!(smoothed > 0);

    // Flatten plateau at (32, 32)
    let flatten_brush = TerrainBrush {
        kind: TerrainBrushKind::Flatten,
        radius: 4.0,
        strength: 1.0,
        target_height: 12.5,
        falloff: 0.0,
        ..TerrainBrush::default()
    };
    engine.apply_brush([32.0, 0.0, 32.0], &flatten_brush)?;
    assert!((engine.sample_height(32.0, 32.0) - 12.5).abs() < 0.01);

    // Paint material channel 2
    let paint_brush = TerrainBrush {
        kind: TerrainBrushKind::PaintMaterial,
        radius: 3.0,
        strength: 1.0,
        material_channel: 2,
        falloff: 0.0,
        ..TerrainBrush::default()
    };
    engine.apply_brush([32.0, 0.0, 32.0], &paint_brush)?;
    let splat = engine.sample_splat(32.0, 32.0);
    assert!(splat[2] > 0.99);
    let sum: f32 = splat.iter().sum();
    assert!((sum - 1.0).abs() < 0.001);

    // Dig voxel tunnel/pit
    let dig_brush = TerrainBrush {
        kind: TerrainBrushKind::DigVoxel,
        radius: 1.8,
        strength: 1.0,
        ..TerrainBrush::default()
    };
    let dug = engine.apply_brush([40.0, 0.0, 40.0], &dig_brush)?;
    assert!(dug > 0);
    assert!(engine.is_voxel_excavated(40, 0, 40));

    // RoadSpline & WaterVolume
    engine.add_road(RoadSpline {
        id: "r1".into(),
        name: "Main Road".into(),
        control_points: vec![[4.0, 2.0, 4.0], [20.0, 2.0, 4.0]],
        width: 3.0,
        shoulder_width: 1.0,
        material_channel: 3,
    })?;
    let road_cells = engine.apply_road(0)?;
    assert!(road_cells > 0);
    assert!((engine.sample_height(12.0, 4.0) - 2.0).abs() < 0.05);
    assert!(engine.sample_splat(12.0, 4.0)[3] > 0.9);

    engine.add_water_volume(WaterVolume {
        id: "lake".into(),
        name: "Basin".into(),
        bounds_min: [48.0, -5.0, 48.0],
        bounds_max: [60.0, 5.0, 60.0],
        surface_y: 3.0,
        flow_direction: [0.0, 0.0],
        density: 1.0,
    })?;
    assert_eq!(engine.water_surface_at(52.0, 52.0), Some(3.0));
    assert_eq!(engine.water_surface_at(10.0, 10.0), None);

    Ok(())
}

#[test]
fn png_heightmap_roundtrip() -> Result<(), Box<dyn Error>> {
    let coord = ChunkCoord::new(0, 0);
    let mut src = TerrainEngine::with_height_bounds(-50.0, 150.0);
    let chunk = src.ensure_chunk(coord);
    for lz in 0..64 {
        for lx in 0..64 {
            let h = -20.0 + (lx as f32 * 1.2) + (lz as f32 * 0.5);
            chunk.set_height(lx, lz, h)?;
        }
    }

    let tmp_dir = std::env::temp_dir();
    let png_path = tmp_dir.join(format!("aurex_world_roundtrip_{}.png", std::process::id()));
    src.export_heightmap_png(&png_path, coord, -50.0, 150.0)?;

    let mut dst = TerrainEngine::with_height_bounds(-50.0, 150.0);
    dst.import_heightmap_png(&png_path, coord, -50.0, 150.0)?;
    let _ = std::fs::remove_file(&png_path);

    let src_chunk = src.get_chunk(coord).ok_or("source chunk missing")?;
    let dst_chunk = dst.get_chunk(coord).ok_or("destination chunk missing")?;

    for lz in 0..64 {
        for lx in 0..64 {
            let h_src = src_chunk.get_height(lx, lz).ok_or("missing src height")?;
            let h_dst = dst_chunk.get_height(lx, lz).ok_or("missing dst height")?;
            assert!(
                (h_src - h_dst).abs() < 0.01,
                "height mismatch at ({lx}, {lz}): {h_src} vs {h_dst}"
            );
        }
    }
    Ok(())
}

#[test]
fn deterministic_worldgen_graph_regenerates_identically() -> Result<(), Box<dyn Error>> {
    let graph_a = WorldGenGraph::default_pipeline(98_765_432, 3);
    let graph_b = WorldGenGraph::default_pipeline(98_765_432, 3);
    let chunk = ChunkCoord::new(2, -1);

    let out_a = graph_a.generate_chunk(chunk)?;
    let out_b = graph_b.generate_chunk(chunk)?;
    assert_eq!(out_a, out_b);
    assert_eq!(out_a.output_digest, out_b.output_digest);

    // Changing generator_version or seed must produce different output.
    let graph_v4 = WorldGenGraph::default_pipeline(98_765_432, 4);
    let out_v4 = graph_v4.generate_chunk(chunk)?;
    assert_ne!(out_a.output_digest, out_v4.output_digest);

    let graph_other_seed = WorldGenGraph::default_pipeline(12345, 3);
    let out_other = graph_other_seed.generate_chunk(chunk)?;
    assert_ne!(out_a.output_digest, out_other.output_digest);

    // Cycle detection rejects invalid DAGs.
    let mut cyclic = WorldGenGraph::new(1, 1);
    cyclic.nodes = vec![
        WorldGenNode::new("a", WorldGenNodeKind::SeedNoise, vec!["b".into()]),
        WorldGenNode::new("b", WorldGenNodeKind::ClimateMap, vec!["a".into()]),
    ];
    assert!(cyclic.validate().is_err());

    Ok(())
}

#[test]
fn hierarchical_astar_routes_around_blocked_and_excavated_cells() -> Result<(), Box<dyn Error>> {
    let mut terrain = TerrainEngine::new();
    let chunk0 = TerrainChunk::new(ChunkCoord::new(0, 0));
    let chunk1 = TerrainChunk::new(ChunkCoord::new(1, 0));
    terrain.insert_chunk(chunk0);
    terrain.insert_chunk(chunk1);

    // Excavate a vertical trench wall at x = 20 from z = 5..=30, leaving gaps around it.
    let dig = TerrainBrush {
        kind: TerrainBrushKind::DigVoxel,
        radius: 0.9,
        strength: 1.0,
        ..TerrainBrush::default()
    };
    for z in 5..=30 {
        terrain.apply_brush([20.5, 0.0, z as f32 + 0.5], &dig)?;
    }

    let mut nav = NavigationEngine::new();
    nav.rebuild_from_terrain(&terrain);

    // Verify excavated trench cells are blocked in navgrid.
    assert!(!nav.is_walkable_world(20.5, 15.5));
    assert!(nav.is_walkable_world(20.5, 3.5));

    // Also place a manual obstacle barrier across chunk border at x = 63, z = 0..=40.
    for z in 0..=40 {
        nav.set_obstacle(63.5, z as f32 + 0.5, true)?;
    }

    // Path across chunks from (10, 15) in chunk (0,0) to (75, 15) in chunk (1,0).
    let path = nav.find_path([10.5, 0.0, 15.5], [75.5, 0.0, 15.5])?;
    assert!(path.len() >= 3);

    // Ensure no waypoint lands inside the excavated trench or manual barrier.
    for wp in &path {
        assert!(
            nav.is_walkable_world(wp[0], wp[2]),
            "waypoint ({}, {}) landed on non-walkable cell",
            wp[0],
            wp[2]
        );
    }

    // Completely enclosing a goal must fail cleanly with Err.
    for dz in -1..=1 {
        for dx in -1..=1 {
            if dx != 0 || dz != 0 {
                nav.set_obstacle(90.5 + dx as f32, 30.5 + dz as f32, true)?;
            }
        }
    }
    let blocked_res = nav.find_path([10.5, 0.0, 15.5], [90.5, 0.0, 30.5]);
    assert!(blocked_res.is_err());

    Ok(())
}

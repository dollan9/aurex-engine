#![forbid(unsafe_code)]

use aurex_core::{EntityUuid, FactionId, SpeciesId};
use aurex_living_world::{
    BuildingRecord, EmergentWorldRules, LivingWorldSimulation, NpcTemplate, SettlementRecord,
    SpeciesDefinition, make_npc_from_entity,
};
use aurex_physics::{BodyKind, ColliderShapeDesc, PhysicsBodyDesc, PhysicsWorld};
use aurex_project::ProjectManager;
use aurex_scripting::BlueprintGraph;
use aurex_session::EngineSession;
use serde_json::json;
use std::path::PathBuf;
use tempfile::tempdir;

fn workspace_test_project(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-projects")
        .join(name)
}

#[test]
fn acceptance_g_engine_reusability_across_distinct_genres() -> Result<(), Box<dyn std::error::Error>>
{
    let reg_dir = tempdir()?;
    let reg_path = reg_dir.path().join("projects.json");

    // 1. Open Orbital Puzzle (living_world = false, npc_engine = false, physics = true).
    let mut puzzle_session = EngineSession::new(ProjectManager::new(&reg_path));
    let puzzle_resp = puzzle_session.execute(aurex_acceptance::cmd(
        "project.open",
        json!({ "path": workspace_test_project("orbital-puzzle") }),
    ));
    assert!(puzzle_resp.ok, "{:?}", puzzle_resp.error);
    let puzzle_manifest = puzzle_session
        .context
        .active_manifest
        .as_ref()
        .ok_or("missing puzzle manifest")?;
    assert!(!puzzle_manifest.modules.living_world);
    assert!(!puzzle_manifest.modules.npc_engine);
    assert!(puzzle_manifest.modules.physics);
    assert_eq!(puzzle_session.context.ecs_world.entity_count(), 0);

    // Run zero-G physics & custom Blueprint puzzle logic without touching Living World.
    let node_uuid = puzzle_session.context.ecs_world.spawn_named(
        "GravityCore",
        aurex_ecs::Transform3D::from_translation(0.0, 5.0, 0.0),
    );
    let mut physics = PhysicsWorld::default();
    physics.register_body(
        node_uuid,
        [0.0, 5.0, 0.0],
        PhysicsBodyDesc {
            kind: BodyKind::Dynamic,
            mass: 1.0,
            restitution: 0.9,
            ..PhysicsBodyDesc::default()
        },
        ColliderShapeDesc::Sphere { radius: 0.5 },
    )?;
    for _ in 0..10 {
        physics.step(1.0 / 60.0);
    }
    let bp = BlueprintGraph::new("GravityToggle");
    assert_eq!(bp.name, "GravityToggle");
    assert_eq!(puzzle_session.simulation.living_world.npcs.len(), 0);

    // 2. Open Frontier Colony (living_world = true, npc_engine = true) with completely custom non-zombie species.
    let mut colony_session = EngineSession::new(ProjectManager::new(&reg_path));
    let colony_resp = colony_session.execute(aurex_acceptance::cmd(
        "project.open",
        json!({ "path": workspace_test_project("frontier-colony") }),
    ));
    assert!(colony_resp.ok, "{:?}", colony_resp.error);
    let colony_manifest = colony_session
        .context
        .active_manifest
        .as_ref()
        .ok_or("missing colony manifest")?;
    assert!(colony_manifest.modules.living_world);
    assert!(colony_manifest.modules.npc_engine);

    let mut sim = LivingWorldSimulation::new(77, EmergentWorldRules::default());
    let mut elk = SpeciesDefinition::new(SpeciesId::new("frost_elk"), "Frost Elk");
    elk.migratory = true;
    elk.group_poolable = true;
    sim.register_species(elk);

    let colony_faction = FactionId(EntityUuid::from_seed_and_index(77, 9001).0);
    sim.add_settlement(SettlementRecord::new(
        EntityUuid::from_seed_and_index(77, 1),
        "Outpost Aurora",
        Some(colony_faction),
        [10.0, 0.0, 10.0],
    ));
    let mut outpost = SettlementRecord::new(
        EntityUuid::from_seed_and_index(77, 2),
        "Timber Depot",
        Some(colony_faction),
        [80.0, 0.0, 40.0],
    );
    outpost.buildings.push(BuildingRecord::new(
        EntityUuid::from_seed_and_index(77, 3),
        "Greenhouse",
        [80.0, 0.0, 40.0],
        Vec::new(),
        0,
    ));
    sim.add_settlement(outpost);

    let colonist = make_npc_from_entity(
        EntityUuid::from_seed_and_index(77, 20),
        "Botanist Lin",
        SpeciesId::new("human"),
        [12.0, 0.0, 10.0],
        &NpcTemplate::default(),
    );
    sim.add_npc(colonist);
    sim.step(1.0);
    assert_eq!(sim.npcs.len(), 1);
    assert!(sim.species_defs.contains_key(&SpeciesId::new("frost_elk")));

    Ok(())
}

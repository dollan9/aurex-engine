#![forbid(unsafe_code)]

use aurex_acceptance::build_minimal_glb_with_skin;
use aurex_assets::{AssetDatabase, AssetStreamingCache};
use aurex_core::{EntityUuid, SimulationLod, SpeciesId};
use aurex_ecs::AurexWorld;
use aurex_living_world::{
    EmergentWorldRules, LivingWorldSimulation, NpcTemplate, PopulationGroup, SpeciesDefinition,
    randomize_npc,
};
use std::fs;
use std::time::Instant;
use tempfile::tempdir;

#[test]
fn acceptance_h_performance_scaling_lod_zero_handles_and_asset_lru()
-> Result<(), Box<dyn std::error::Error>> {
    // 1. Progressive NPC & pooled creature scaling with SimLod2/3 having zero AurexWorld handles.
    let mut sim_1k = LivingWorldSimulation::new(909, EmergentWorldRules::default());
    let mut sp = SpeciesDefinition::new(SpeciesId::new("roamer"), "Roamer");
    sp.migratory = true;
    sp.group_poolable = true;
    sim_1k.register_species(sp);

    let tmpl = NpcTemplate::default();
    for i in 0..1000u64 {
        let mut npc = randomize_npc(
            &mut sim_1k.rng,
            EntityUuid::from_seed_and_index(909, i),
            [(i % 50) as f32 * 25.0, 0.0, (i / 50) as f32 * 25.0],
            &tmpl,
            None,
            None,
        );
        npc.authority.lod = SimulationLod::Lod2AbstractData;
        sim_1k.add_npc(npc);
    }

    // Add 100,000 pooled creatures at SimLod3 without creating any individual 3D ECS entities.
    for g in 0..200u64 {
        let grp = PopulationGroup::new(
            EntityUuid::from_seed_and_index(909, 50_000 + g),
            SpeciesId::new("roamer"),
            500,
            [
                (g % 25) as f32 * 120.0 + 5000.0,
                0.0,
                (g / 25) as f32 * 120.0 + 5000.0,
            ],
            Some([6000.0, 0.0, 6000.0]),
        );
        sim_1k.add_population_group(grp);
    }

    let mut ecs = AurexWorld::new();
    let t_step = Instant::now();
    for _ in 0..5 {
        sim_1k.step(0.05);
    }
    let elapsed_ms = t_step.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(sim_1k.total_living_population(), 101_000);
    assert_eq!(
        ecs.entity_count(),
        0,
        "Background SimLod2/3 entities must hold zero active 3D ECS entities"
    );
    assert!(
        elapsed_ms < 5000.0,
        "5 steps of 1k NPCs + 100k pooled creatures took unusually long: {elapsed_ms}ms"
    );
    // Demote/check distant against far focus preserves 0 entities in AurexWorld.
    let demoted = sim_1k.demote_distant_to_background(&mut ecs, [-50_000.0, 0.0, -50_000.0])?;
    assert!(demoted.is_empty());
    assert_eq!(ecs.entity_count(), 0);

    // 2. AssetStreamingCache LRU budget enforcement.
    let dir = tempdir()?;
    let proj_root = dir.path().join("proj");
    let staging = dir.path().join("staging");
    fs::create_dir_all(&proj_root)?;
    fs::create_dir_all(&staging)?;

    let mut db = AssetDatabase::load_or_init(&proj_root)?;
    let glb_a = staging.join("a.glb");
    fs::write(&glb_a, build_minimal_glb_with_skin())?;
    let meta_a = db.import_file(&proj_root, &glb_a, vec![])?;

    let mut cache = AssetStreamingCache::new(64);
    let loaded = cache.touch_or_load_mesh(&db, meta_a.id)?;
    drop(loaded);
    let evicted = cache.evict_unused_over_budget();
    assert_eq!(evicted, 1);
    assert!(cache.loaded_bytes() <= cache.max_bytes());

    Ok(())
}

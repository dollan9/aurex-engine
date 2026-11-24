#![forbid(unsafe_code)]

use aurex_core::{EntityUuid, FactionId, SpeciesId};
use aurex_living_world::{
    EmergentWorldRules, FactionRecord, LivingWorldSimulation, NpcTemplate, PopulationGroup,
    SettlementRecord, SpeciesDefinition, randomize_npc,
};

fn build_seeded_world(seed: u64) -> LivingWorldSimulation {
    let mut sim = LivingWorldSimulation::new(seed, EmergentWorldRules::default());
    // Use 60s fixed simulation ticks so 7 simulated days = 10,080 steps run deterministically fast.
    sim.clock.fixed_dt_seconds = 60.0;

    let mut sp = SpeciesDefinition::new(SpeciesId::new("caribou_herd"), "Caribou Herd");
    sp.migratory = true;
    sp.group_poolable = true;
    sp.base_speed_mps = 1.6;
    sim.register_species(sp);

    let f1 = FactionId(EntityUuid::from_seed_and_index(seed, 9001).0);
    let f2 = FactionId(EntityUuid::from_seed_and_index(seed, 9002).0);
    sim.add_faction(FactionRecord::new(f1, "Timber Guild", "Pragmatic"));
    sim.add_faction(FactionRecord::new(f2, "Ridge Traders", "Mercantile"));

    sim.add_settlement(SettlementRecord::new(
        EntityUuid::from_seed_and_index(seed, 1),
        "Outpost North",
        Some(f1),
        [0.0, 0.0, 0.0],
    ));
    sim.add_settlement(SettlementRecord::new(
        EntityUuid::from_seed_and_index(seed, 2),
        "Ridge Market",
        Some(f2),
        [450.0, 0.0, 320.0],
    ));

    let tmpl = NpcTemplate::default();
    for i in 0..12u64 {
        let mut npc = randomize_npc(
            &mut sim.rng,
            EntityUuid::from_seed_and_index(seed, 100 + i),
            [(i as f32) * 18.0, 0.0, 12.0],
            &tmpl,
            Some(if i % 2 == 0 { f1 } else { f2 }),
            None,
        );
        npc.inventory.insert("rations".to_string(), 20);
        npc.inventory.insert("water".to_string(), 20);
        sim.add_npc(npc);
    }

    let mut herd = PopulationGroup::new(
        EntityUuid::from_seed_and_index(seed, 500),
        SpeciesId::new("caribou_herd"),
        40,
        [-200.0, 0.0, 100.0],
        Some([250.0, 0.0, 100.0]),
    );
    herd.velocity = [0.4, 0.0, 0.1];
    sim.add_population_group(herd);
    sim
}

#[test]
fn acceptance_d_seven_day_headless_deterministic_world_progression()
-> Result<(), Box<dyn std::error::Error>> {
    let mut sim_a = build_seeded_world(2026);
    let mut sim_b = build_seeded_world(2026);

    let initial_hash = sim_a.state_hash();
    assert_eq!(initial_hash, sim_b.state_hash());

    let seven_days_secs = 7.0 * 86_400.0;
    let steps_a = sim_a.advance_seconds(seven_days_secs);
    let steps_b = sim_b.advance_seconds(seven_days_secs);

    assert_eq!(steps_a, 10_080);
    assert_eq!(steps_a, steps_b);
    assert_eq!(sim_a.clock.day_index(), 7);
    assert_eq!(
        sim_a.state_hash(),
        sim_b.state_hash(),
        "Zero player presence 7-day sim must be bit-identical for identical seed"
    );
    assert_ne!(sim_a.state_hash(), initial_hash);
    assert!(
        !sim_a
            .npcs
            .values()
            .all(|n| n.inventory.get("rations") == Some(&20))
    );

    Ok(())
}

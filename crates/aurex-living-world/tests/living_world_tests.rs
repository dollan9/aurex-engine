#![forbid(unsafe_code)]

use aurex_core::{
    AuthorityState, DeterministicRng, EngineError, EngineResult, EntityUuid, FactionId,
    SimulationClock, SimulationLod, SpeciesId, StructuralPartId,
};
use aurex_ecs::AurexWorld;
use aurex_living_world::{
    ActiveRaidState, BrainContext, BrainEdge, BrainEvaluator, BrainGraph, BrainNode, BrainNodeKind,
    BuildingPopulationSlot, BuildingRecord, CustomBrainRegistry, EmergentWorldRules,
    EnvironmentFactors, FactionRecord, LivingWorldSimulation, NpcTemplate, PerceivedTarget,
    PerceptionEngine, PopulationGroup, SettlementRecord, SoundEmission, SpatialHashGrid,
    SpeciesDefinition, TrustDeedKind, make_npc_from_entity, randomize_npc,
};
use aurex_scene::StructuralPartRecord;
use std::collections::BTreeMap;
use std::sync::Arc;

fn build_deterministic_world(seed: u64) -> LivingWorldSimulation {
    let mut sim = LivingWorldSimulation::new(seed, EmergentWorldRules::default());
    // Use 300s (5-minute) macro ticks so 7 full simulated days run rapidly and deterministically.
    sim.clock = SimulationClock::with_fixed_dt(300.0);

    let mut nocturnal_species =
        SpeciesDefinition::new(SpeciesId::new("nocturnal_stalker"), "Nocturnal Stalker");
    nocturnal_species.sleeper_capable = true;
    nocturnal_species.nocturnal_boost = 1.4;
    nocturnal_species.pack_behavior = true;
    nocturnal_species.can_use_tools = false;
    nocturnal_species.migratory = true;
    nocturnal_species.group_poolable = true;
    sim.register_species(nocturnal_species);

    let faction_a = FactionId::new();
    let faction_b = FactionId::new();
    // Use deterministic FactionIds derived from seed so two runs with same seed match bit-for-bit.
    let f_a_uuid = EntityUuid::from_seed_and_index(seed, 9001);
    let f_b_uuid = EntityUuid::from_seed_and_index(seed, 9002);
    let _ = (faction_a, faction_b);
    let faction_a = FactionId(f_a_uuid.0);
    let faction_b = FactionId(f_b_uuid.0);

    let mut rec_a = FactionRecord::new(faction_a, "Valley Wardens", "mutual_defense");
    rec_a.stockpiles.insert("rations".to_string(), 40);
    rec_a.set_war_with(faction_b, true);
    let mut rec_b = FactionRecord::new(faction_b, "Ridge Raiders", "scavenger_expansion");
    rec_b.stockpiles.insert("rations".to_string(), 20);
    rec_b.set_war_with(faction_a, true);
    sim.add_faction(rec_a);
    sim.add_faction(rec_b);

    let template = NpcTemplate::default();
    let mut rng_setup = DeterministicRng::from_seed(seed ^ 0x5555);
    for i in 0..8_u64 {
        let id = EntityUuid::from_seed_and_index(seed, i + 1);
        let faction = if i < 4 {
            Some(faction_a)
        } else {
            Some(faction_b)
        };
        let pos = [(i as f32) * 18.0, 0.0, if i < 4 { 0.0 } else { 140.0 }];
        let mut npc = randomize_npc(&mut rng_setup, id, pos, &template, faction, None);
        npc.inventory.insert("rations".to_string(), 15);
        npc.inventory.insert("water".to_string(), 15);
        sim.add_npc(npc);
    }

    let group_id = EntityUuid::from_seed_and_index(seed, 500);
    let group = PopulationGroup::new(
        group_id,
        SpeciesId::new("nocturnal_stalker"),
        18,
        [1200.0, 0.0, 1200.0],
        Some([900.0, 0.0, 900.0]),
    );
    sim.add_population_group(group);

    sim
}

#[test]
fn deterministic_replay_seven_days_identical_hash() {
    let mut sim_a = build_deterministic_world(2026_1124);
    let mut sim_b = build_deterministic_world(2026_1124);

    let seven_days_seconds = 7.0 * 86_400.0;
    let steps_a = sim_a.advance_seconds(seven_days_seconds);
    let steps_b = sim_b.advance_seconds(seven_days_seconds);

    assert_eq!(steps_a, steps_b);
    assert_eq!(sim_a.clock.day_index(), 7);
    assert_eq!(sim_a.state_hash(), sim_b.state_hash());
    assert_eq!(sim_a.event_history, sim_b.event_history);

    // Different seed must produce a divergent state hash.
    let mut sim_c = build_deterministic_world(9999_1111);
    sim_c.advance_seconds(seven_days_seconds);
    assert_ne!(sim_a.state_hash(), sim_c.state_hash());
}

#[test]
fn non_omniscient_hidden_base_walk_past_vs_los_discovery() {
    let rules = EmergentWorldRules::default();
    assert!(!rules.omniscient_player_knowledge);
    assert!(!rules.player_centric_raids);
    assert!(!rules.auto_respawn_cleared_buildings);

    let template = NpcTemplate::default();
    let scout_id = EntityUuid::from_seed_and_index(77, 1);
    let mut scout = make_npc_from_entity(
        scout_id,
        "Scout",
        SpeciesId::new("human"),
        [0.0, 0.0, 0.0],
        &template,
    );
    // Scout faces +X (yaw = 0 rad), while concealed base sits behind/sideways at -Z with high stealth.
    scout.facing_yaw_rad = 0.0;

    let hidden_base_id = EntityUuid::from_seed_and_index(77, 99);
    let concealed_target = PerceivedTarget {
        id: hidden_base_id,
        position: [12.0, 0.0, -40.0],
        is_concealed_base: true,
        stealth_factor: 0.90,
        noise_db: 0.0,
        occluded_by_terrain_or_walls: true,
        faction: None,
    };

    let engine = PerceptionEngine::default();
    let env = EnvironmentFactors {
        ambient_light: 0.35,
        fog_density: 0.5,
        vegetation_cover: 0.6,
        ambient_noise_db: 32.0,
    };

    // Walk past without line-of-sight and without noise -> 0 discoveries.
    let outcome_walk_past =
        engine.evaluate_perception(&mut scout, &[concealed_target], &[], &[], &env, &rules, 10);
    assert!(outcome_walk_past.newly_discovered_bases.is_empty());
    assert!(!scout.knowledge.knows_base(hidden_base_id));
    assert!(scout.knowledge.discovered_bases.is_empty());

    // Now scout turns directly toward the base with clear LoS in daylight and low stealth.
    scout.position = [12.0, 0.0, -25.0];
    scout.facing_yaw_rad = -std::f32::consts::FRAC_PI_2; // facing -Z toward [12, 0, -40]
    let clear_env = EnvironmentFactors::default();
    let visible_base = PerceivedTarget {
        id: hidden_base_id,
        position: [12.0, 0.0, -40.0],
        is_concealed_base: true,
        stealth_factor: 0.05,
        noise_db: 0.0,
        occluded_by_terrain_or_walls: false,
        faction: None,
    };

    let outcome_los = engine.evaluate_perception(
        &mut scout,
        &[visible_base],
        &[],
        &[],
        &clear_env,
        &rules,
        20,
    );
    assert_eq!(outcome_los.newly_discovered_bases, vec![hidden_base_id]);
    assert!(scout.knowledge.knows_base(hidden_base_id));

    // Also verify acoustic discovery when loud base generator noise exceeds ambient threshold.
    let listener_id = EntityUuid::from_seed_and_index(77, 2);
    let mut listener = make_npc_from_entity(
        listener_id,
        "Listener",
        SpeciesId::new("human"),
        [12.0, 0.0, -25.0],
        &template,
    );
    let loud_sound = SoundEmission {
        source_id: Some(hidden_base_id),
        position: [12.0, 0.0, -40.0],
        decibels: 80.0,
        tag: "generator_hum".to_string(),
        is_base_activity: true,
        age_seconds: 0.0,
    };
    let outcome_sound = engine.evaluate_perception(
        &mut listener,
        &[],
        &[loud_sound],
        &[],
        &clear_env,
        &rules,
        21,
    );
    assert_eq!(outcome_sound.newly_discovered_bases, vec![hidden_base_id]);
    assert!(listener.knowledge.knows_base(hidden_base_id));
}

#[test]
fn offscreen_raid_and_mid_raid_promotion_without_duplicates() -> EngineResult<()> {
    let mut sim = LivingWorldSimulation::new(4242, EmergentWorldRules::default());

    let att_faction = FactionId(EntityUuid::from_seed_and_index(42, 100).0);
    let def_faction = FactionId(EntityUuid::from_seed_and_index(42, 200).0);

    let mut f_att = FactionRecord::new(att_faction, "Iron Hawks", "expansionist");
    f_att.stockpiles.insert("rations".to_string(), 5);
    let mut f_def = FactionRecord::new(def_faction, "Oak Haven", "agrarian");
    f_def.stockpiles.insert("rations".to_string(), 25);
    f_def.stockpiles.insert("meds".to_string(), 10);
    sim.add_faction(f_att);
    sim.add_faction(f_def);

    let settlement_id = EntityUuid::from_seed_and_index(42, 300);
    let building_id = EntityUuid::from_seed_and_index(42, 301);
    let gate_part_id = StructuralPartId::from_building_and_slot(building_id, 0, "main_gate");
    let wall_part_id = StructuralPartId::from_building_and_slot(building_id, 1, "north_wall");

    let building = BuildingRecord::new(
        building_id,
        "Gatehouse",
        [500.0, 0.0, 500.0],
        vec![
            StructuralPartRecord::new(gate_part_id, "Main Gate", "door", 120.0),
            StructuralPartRecord::new(wall_part_id, "North Wall", "wall", 200.0),
        ],
        0,
    );
    let mut settlement = SettlementRecord::new(
        settlement_id,
        "Oak Haven",
        Some(def_faction),
        [500.0, 0.0, 500.0],
    );
    settlement.defense_level = 0.85;
    settlement.buildings.push(building);
    sim.add_settlement(settlement);

    let template = NpcTemplate::default();
    let mut attacker_ids = Vec::new();
    for i in 0..4_u64 {
        let id = EntityUuid::from_seed_and_index(42, 1000 + i);
        let mut npc = make_npc_from_entity(
            id,
            format!("Attacker-{i}"),
            SpeciesId::new("human"),
            [505.0 + i as f32, 0.0, 505.0],
            &template,
        );
        npc.faction = Some(att_faction);
        npc.skills.insert("combat".to_string(), 0.75);
        npc.inventory.insert("ammo".to_string(), 12);
        sim.add_npc(npc);
        attacker_ids.push(id);
    }

    let mut defender_ids = Vec::new();
    for i in 0..3_u64 {
        let id = EntityUuid::from_seed_and_index(42, 2000 + i);
        let mut npc = make_npc_from_entity(
            id,
            format!("Defender-{i}"),
            SpeciesId::new("human"),
            [498.0 + i as f32, 0.0, 498.0],
            &template,
        );
        npc.faction = Some(def_faction);
        // First defender is wounded and likely falls permanently during offscreen rounds,
        // while the remaining garrison holds out so the raid is still active for mid-raid promotion.
        if i == 0 {
            npc.health = 35.0;
            npc.max_health = 100.0;
        } else {
            npc.health = 180.0;
            npc.max_health = 180.0;
        }
        npc.skills.insert("combat".to_string(), 0.25);
        npc.inventory.insert("ammo".to_string(), 6);
        sim.add_npc(npc);
        defender_ids.push(id);
    }

    let raid_id = EntityUuid::from_seed_and_index(42, 9999);
    let raid = ActiveRaidState::new(
        raid_id,
        att_faction,
        Some(def_faction),
        settlement_id,
        Some(building_id),
        attacker_ids.clone(),
        defender_ids.clone(),
        5,
    );
    sim.start_raid(raid);

    // Run 2 offscreen raid steps.
    sim.step(1.0);
    sim.step(1.0);

    let raid_state = sim
        .active_raids
        .get(&raid_id)
        .ok_or_else(|| EngineError::not_found("raid missing"))?;
    assert!(raid_state.ammo_expended > 0);
    assert!(raid_state.casualties > 0);
    assert!(!raid_state.damaged_parts.is_empty());

    let damaged_building = sim
        .settlements
        .get(&settlement_id)
        .and_then(|s| s.buildings.first())
        .ok_or_else(|| EngineError::not_found("building missing"))?;
    let any_part_damaged = damaged_building
        .structural_parts
        .iter()
        .any(|p| p.health < p.max_health);
    assert!(any_part_damaged);

    // Ensure at least one entity suffered ammo loss or health loss; verify dead count stays permanent.
    let dead_before_promotion = attacker_ids
        .iter()
        .chain(defender_ids.iter())
        .filter(|id| sim.npcs.get(id).is_some_and(|n| !n.alive))
        .count();
    let alive_participants = attacker_ids
        .iter()
        .chain(defender_ids.iter())
        .filter(|id| sim.npcs.get(id).is_some_and(|n| n.alive))
        .count();
    assert!(dead_before_promotion > 0 || alive_participants < 7);

    // Mid-raid promotion when player approaches [500, 0, 500].
    let mut ecs = AurexWorld::new();
    // Pre-spawn one surviving participant to verify zero entity duplication!
    if let Some(first_alive_id) = attacker_ids
        .iter()
        .find(|id| sim.npcs.get(id).is_some_and(|n| n.alive))
        .copied()
    {
        ecs.spawn_with_uuid(
            first_alive_id,
            "PreExisting",
            aurex_ecs::Transform3D::from_translation(505.0, 0.0, 505.0),
        )?;
    }

    let promoted = sim.promote_to_active_3d(&mut ecs, [500.0, 0.0, 500.0])?;
    assert!(!promoted.is_empty());
    assert_eq!(ecs.entity_count(), alive_participants);

    // Repeating promote_to_active_3d must NOT duplicate any entities or error.
    let _ = sim.promote_to_active_3d(&mut ecs, [500.0, 0.0, 500.0])?;
    assert_eq!(ecs.entity_count(), alive_participants);

    let promoted_raid = sim
        .active_raids
        .get(&raid_id)
        .ok_or_else(|| EngineError::not_found("raid missing after promotion"))?;
    assert!(promoted_raid.promoted_to_3d);
    assert!(!promoted_raid.active);

    for id in attacker_ids.iter().chain(defender_ids.iter()) {
        if let Some(npc) = sim.npcs.get(id) {
            if npc.alive {
                assert_eq!(npc.authority.state, AuthorityState::ActiveRuntime3D);
                assert_eq!(npc.authority.lod, SimulationLod::Lod0Full3D);
                assert!(ecs.identities.get_entity(*id).is_some());
            } else {
                assert!(ecs.identities.get_entity(*id).is_none());
            }
        }
    }

    Ok(())
}

#[test]
fn sleeper_building_clearance_permanence_and_group_split_merge_conservation() -> EngineResult<()> {
    let mut sim = LivingWorldSimulation::new(8080, EmergentWorldRules::default());
    sim.clock = SimulationClock::with_fixed_dt(3600.0);

    let sleeper_species = SpeciesId::new("dormant_crawler");
    let mut def = SpeciesDefinition::new(sleeper_species.clone(), "Dormant Crawler");
    def.sleeper_capable = true;
    def.group_poolable = true;
    def.migratory = true;
    sim.register_species(def);

    // 1. Cleared building remains cleared over 48 simulated hours when auto_respawn == false.
    let settlement_id = EntityUuid::from_seed_and_index(80, 1);
    let building_id = EntityUuid::from_seed_and_index(80, 2);
    let mut building = BuildingRecord::new(
        building_id,
        "Warehouse B",
        [200.0, 0.0, 200.0],
        Vec::new(),
        6,
    );
    building.add_population_slot(BuildingPopulationSlot::new(sleeper_species.clone(), 6, 10));
    let mut settlement = SettlementRecord::new(settlement_id, "Depot", None, [200.0, 0.0, 200.0]);
    settlement.buildings.push(building);
    sim.add_settlement(settlement);

    assert_eq!(sim.total_living_population(), 6);
    assert!(sim.clear_building_occupants(settlement_id, building_id));
    assert_eq!(sim.total_living_population(), 0);

    sim.advance_seconds(48.0 * 3600.0);
    let cleared_b = sim
        .settlements
        .get(&settlement_id)
        .and_then(|s| s.buildings.first())
        .ok_or_else(|| EngineError::not_found("building missing"))?;
    assert!(cleared_b.cleared);
    assert_eq!(cleared_b.dormant_occupants_remaining, 0);

    // Only explicit natural migration repopulates the cleared building.
    let b_mut = sim
        .settlements
        .get_mut(&settlement_id)
        .and_then(|s| s.buildings.first_mut())
        .ok_or_else(|| EngineError::not_found("building missing"))?;
    let accepted = b_mut.migrate_occupants_in(&sleeper_species, 3);
    assert_eq!(accepted, 3);
    assert!(!b_mut.cleared);
    assert_eq!(b_mut.dormant_occupants_remaining, 3);

    // 2. PopulationGroup split/merge exact population conservation.
    let group_id = EntityUuid::from_seed_and_index(80, 50);
    let group = PopulationGroup::new(group_id, sleeper_species, 24, [1500.0, 0.0, 1500.0], None);
    sim.add_population_group(group);
    assert_eq!(sim.total_living_population(), 3 + 24);

    let mut ecs = AurexWorld::new();
    // Focus right on the group -> splits 24 pooled members into 24 individual NpcRecords + spawns in 3D.
    let _ = sim.promote_to_active_3d(&mut ecs, [1500.0, 0.0, 1500.0])?;
    assert_eq!(
        sim.population_groups
            .get(&group_id)
            .map(|g| g.count)
            .unwrap_or(999),
        0
    );
    assert_eq!(sim.npcs.len(), 24);
    assert_eq!(ecs.entity_count(), 24);
    assert_eq!(sim.total_living_population(), 3 + 24);

    // Simulate 5 members dying while active in 3D.
    let member_ids: Vec<EntityUuid> = sim.npcs.keys().copied().collect();
    for dead_id in member_ids.iter().take(5) {
        if let Some(npc) = sim.npcs.get_mut(dead_id) {
            npc.alive = false;
            npc.health = 0.0;
        }
    }
    assert_eq!(sim.total_living_population(), 3 + 19);

    // Move focus far away (> lod2_exit_m = 950m) -> demotes and merges back to PopulationGroup!
    let _ = sim.demote_distant_to_background(&mut ecs, [0.0, 0.0, 0.0])?;
    assert_eq!(ecs.entity_count(), 0);
    let merged_group_count = sim
        .population_groups
        .get(&group_id)
        .map(|g| g.count)
        .unwrap_or(0);
    assert_eq!(merged_group_count, 19);
    assert_eq!(sim.total_living_population(), 3 + 19);

    Ok(())
}

#[test]
fn spatial_grid_50000_entities_neighbor_lookup_and_removal() {
    let mut grid = SpatialHashGrid::new(16.0);
    for i in 0..50_000_u64 {
        let id = EntityUuid::from_seed_and_index(1234, i);
        let x = ((i % 250) as f32) * 10.0;
        let z = ((i / 250) as f32) * 10.0;
        grid.upsert(id, [x, 0.0, z]);
    }
    assert_eq!(grid.len(), 50_000);

    let neighbors = grid.query_radius([500.0, 0.0, 500.0], 15.0);
    assert!(!neighbors.is_empty());
    assert!(neighbors.len() < 20);
    for (_, dist) in &neighbors {
        assert!(*dist <= 15.0001);
    }

    let moved_id = EntityUuid::from_seed_and_index(1234, 0);
    grid.upsert(moved_id, [502.0, 0.0, 502.0]);
    let updated_neighbors = grid.query_radius([500.0, 0.0, 500.0], 5.0);
    assert!(updated_neighbors.iter().any(|(id, _)| *id == moved_id));

    assert!(grid.remove(moved_id));
    assert_eq!(grid.len(), 49_999);
}

#[test]
fn memory_decay_rumor_propagation_betrayal_and_offline_brain() {
    let template = NpcTemplate::default();
    let leader_id = EntityUuid::from_seed_and_index(55, 1);
    let follower_id = EntityUuid::from_seed_and_index(55, 2);
    let listener_id = EntityUuid::from_seed_and_index(55, 3);

    let mut follower = make_npc_from_entity(
        follower_id,
        "Follower",
        SpeciesId::new("human"),
        [0.0, 0.0, 0.0],
        &template,
    );
    follower.memory.record_event(
        1,
        "ambush",
        Some("Old_Bridge".to_string()),
        Some([40.0, 0.0, 12.0]),
        Some(leader_id),
        "Ambush near Old Bridge",
        -0.85,
        0.95,
    );

    let mut listener = make_npc_from_entity(
        listener_id,
        "Listener",
        SpeciesId::new("human"),
        [2.0, 0.0, 0.0],
        &template,
    );

    let shared = follower
        .memory
        .share_rumor_with(&mut listener.memory, 0.8, 3);
    assert_eq!(shared, 1);
    let recalled = listener.memory.recall_by_tag("ambush");
    assert_eq!(recalled.len(), 1);
    assert!(recalled[0].is_rumor);
    assert_eq!(recalled[0].hop_count, 1);

    // Decay over 48 hours retains high-emotion long-term memory with reduced salience.
    follower.memory.decay(48.0);
    assert!(!follower.memory.long_term.is_empty());

    // Betrayal risk check: well-fed loyal follower has low betrayal risk; neglected greedy
    // starved follower has high betrayal risk and selects "betray" in BrainEvaluator.
    follower.personality.loyalty = 0.9;
    follower.personality.greed = 0.1;
    let loyal_risk = follower.relationships.evaluate_betrayal_risk(
        leader_id,
        &follower.personality,
        &follower.needs,
    );
    assert!(loyal_risk < 0.2);

    follower.personality.loyalty = 0.05;
    follower.personality.greed = 0.95;
    follower.needs.hunger = 0.05;
    follower.needs.thirst = 0.05;
    follower.needs.safety = 0.10;
    follower.needs.morale = 0.10;
    follower.inventory.insert("rations".to_string(), 0);
    follower.relationships.adjust_interaction(
        leader_id,
        -0.2,
        -0.3,
        0.8,
        Some("abandoned".to_string()),
    );
    let high_risk = follower.relationships.evaluate_betrayal_risk(
        leader_id,
        &follower.personality,
        &follower.needs,
    );
    assert!(high_risk >= 0.65);

    let mut graph = BrainGraph::default_autonomous("test_brain");
    graph.nodes.push(BrainNode {
        id: "custom_hook".to_string(),
        kind: BrainNodeKind::CustomRustLogic("urgent_signal".to_string()),
        label: "Urgent Signal".to_string(),
        weight: 1.0,
        params: BTreeMap::new(),
    });
    graph.edges.push(BrainEdge {
        from_node: "risk".to_string(),
        to_node: "betray".to_string(),
        weight: 1.5,
        condition: None,
    });

    let mut registry = CustomBrainRegistry::new();
    registry.register("urgent_signal", Arc::new(|_npc, _ctx, _params| 0.1));

    let mut rng = DeterministicRng::from_seed(333);
    let ctx = BrainContext {
        sim_tick: 12,
        betrayal_risk: high_risk,
        ..BrainContext::default()
    };
    let trace = BrainEvaluator.evaluate(&graph, &follower, &ctx, &mut rng, Some(&registry));
    assert_eq!(trace.chosen_action, "betray");
    assert_eq!(trace.sim_tick, 12);
    assert!(!trace.reasoning_steps.is_empty());
}

#[test]
fn companion_recruitment_partnership_offspring_succession_caravan_and_sleeper_awakening()
-> EngineResult<()> {
    let mut sim = LivingWorldSimulation::new(9090, EmergentWorldRules::default());
    let tpl = NpcTemplate::default();
    let actor = EntityUuid::from_seed_and_index(90, 1);
    let survivor_a = EntityUuid::from_seed_and_index(90, 2);
    let survivor_b = EntityUuid::from_seed_and_index(90, 3);
    let faction_id = FactionId::new();

    let mut f = FactionRecord::new(faction_id, "Freeholders", "Mutual defense");
    f.leader = Some(survivor_a);
    sim.add_faction(f);

    let mut npc_a = make_npc_from_entity(
        survivor_a,
        "Ari",
        SpeciesId::new("human"),
        [0.0, 0.0, 0.0],
        &tpl,
    );
    npc_a.faction = Some(faction_id);
    npc_a.age = 24;
    let mut npc_b = make_npc_from_entity(
        survivor_b,
        "Bram",
        SpeciesId::new("human"),
        [1.0, 0.0, 0.0],
        &tpl,
    );
    npc_b.faction = Some(faction_id);
    npc_b.age = 26;
    sim.add_npc(npc_a);
    sim.add_npc(npc_b);

    // 1. Earned-trust companion recruitment
    assert!(!sim.record_trust_interaction(actor, survivor_a, TrustDeedKind::Fed));
    assert!(sim.record_trust_interaction(actor, survivor_a, TrustDeedKind::Rescued));
    assert_eq!(
        sim.npcs
            .get(&survivor_a)
            .and_then(|n| n.recruited_companion_of),
        Some(actor)
    );

    // 2. Romance partnership, offspring, and aging
    assert!(sim.form_partnership(survivor_a, survivor_b, 0.85));
    let child_id = sim
        .spawn_offspring(survivor_a, survivor_b, "Cora")
        .ok_or_else(|| EngineError::validation("failed to spawn offspring"))?;
    assert_eq!(sim.npcs.get(&child_id).map(|n| n.age), Some(0));
    sim.advance_year_aging(3);
    assert_eq!(sim.npcs.get(&child_id).map(|n| n.age), Some(3));

    // 3. Faction succession when leader dies
    if let Some(a) = sim.npcs.get_mut(&survivor_a) {
        a.alive = false;
    }
    let next_leader = sim.resolve_faction_succession(faction_id);
    assert_eq!(next_leader, Some(survivor_b));

    // 4. Trade caravan movement and permanent wipeout if traders die
    let s1 = EntityUuid::from_seed_and_index(90, 10);
    let s2 = EntityUuid::from_seed_and_index(90, 11);
    sim.add_settlement(SettlementRecord::new(
        s1,
        "North",
        Some(faction_id),
        [0.0, 0.0, 0.0],
    ));
    sim.add_settlement(SettlementRecord::new(
        s2,
        "South",
        Some(faction_id),
        [200.0, 0.0, 0.0],
    ));
    let caravan_id = sim.commission_caravan(
        faction_id,
        s1,
        s2,
        vec![survivor_b],
        BTreeMap::from([("grain".into(), 12)]),
    )?;
    sim.step(1.0);
    assert!(
        sim.caravans
            .get(&caravan_id)
            .is_some_and(|c| c.alive && c.position[0] > 0.0)
    );
    if let Some(b) = sim.npcs.get_mut(&survivor_b) {
        b.alive = false;
    }
    sim.step(1.0);
    assert!(sim.caravans.get(&caravan_id).is_some_and(|c| !c.alive));

    // 5. Dormant building sleeper awakening without breaking cleared permanence
    let b_id = EntityUuid::from_seed_and_index(90, 20);
    let mut b = BuildingRecord::new(b_id, "Substation", [50.0, 0.0, 50.0], Vec::new(), 3);
    b.add_population_slot(BuildingPopulationSlot::new(SpeciesId::new("human"), 3, 5));
    if let Some(st) = sim.settlements.get_mut(&s1) {
        st.buildings.push(b);
    }
    let awakened = sim.awaken_dormant_in_building(s1, b_id, 2);
    assert_eq!(awakened.len(), 2);
    assert!(sim.clear_building_occupants(s1, b_id));
    assert!(sim.awaken_dormant_in_building(s1, b_id, 5).is_empty());

    Ok(())
}

#![forbid(unsafe_code)]

use aurex_core::{ChunkCoord, EntityUuid, FactionId, SpeciesId, StructuralPartId};
use aurex_ecs::AurexWorld;
use aurex_living_world::{
    ActiveRaidState, BuildingRecord, EmergentWorldRules, FactionRecord, LivingWorldSimulation,
    NpcTemplate, SettlementRecord, make_npc_from_entity,
};
use aurex_persistence::SaveEngine;
use aurex_scene::StructuralPartRecord;
use std::collections::HashSet;
use tempfile::tempdir;

#[test]
fn acceptance_e_persistent_raid_damage_save_and_mid_raid_promotion()
-> Result<(), Box<dyn std::error::Error>> {
    let mut sim = LivingWorldSimulation::new(5050, EmergentWorldRules::default());

    let raiders = FactionId(EntityUuid::from_seed_and_index(5050, 9001).0);
    let settlers = FactionId(EntityUuid::from_seed_and_index(5050, 9002).0);
    let mut f_raiders = FactionRecord::new(raiders, "Iron Raiders", "Aggressive");
    f_raiders.set_war_with(settlers, true);
    let mut f_settlers = FactionRecord::new(settlers, "Valley Watch", "Defensive");
    f_settlers.set_war_with(raiders, true);
    sim.add_faction(f_raiders);
    sim.add_faction(f_settlers);

    let settlement_id = EntityUuid::from_seed_and_index(5050, 1);
    let building_id = EntityUuid::from_seed_and_index(5050, 2);
    let gate_part = StructuralPartId(1);
    let wall_part = StructuralPartId(2);
    let building = BuildingRecord::new(
        building_id,
        "WatchGatehouse",
        [120.0, 0.0, 80.0],
        vec![
            StructuralPartRecord::new(gate_part, "SouthGate", "door", 100.0),
            StructuralPartRecord::new(wall_part, "WestWall", "wall", 140.0),
        ],
        0,
    );
    let mut settlement = SettlementRecord::new(
        settlement_id,
        "Valley Bastion",
        Some(settlers),
        [120.0, 0.0, 80.0],
    );
    settlement.buildings.push(building);
    sim.add_settlement(settlement);

    let mut attacker_ids = Vec::new();
    let mut defender_ids = Vec::new();
    for i in 0..3u64 {
        let mut att = make_npc_from_entity(
            EntityUuid::from_seed_and_index(5050, 100 + i),
            format!("Raider_{i}"),
            SpeciesId::new("human"),
            [115.0 + i as f32, 0.0, 75.0],
            &NpcTemplate::default(),
        );
        att.faction = Some(raiders);
        att.inventory.insert("ammo".to_string(), 15);
        attacker_ids.push(att.id);
        sim.add_npc(att);

        let mut def = make_npc_from_entity(
            EntityUuid::from_seed_and_index(5050, 200 + i),
            format!("Guard_{i}"),
            SpeciesId::new("human"),
            [121.0 + i as f32, 0.0, 81.0],
            &NpcTemplate::default(),
        );
        def.faction = Some(settlers);
        def.inventory.insert("ammo".to_string(), 12);
        defender_ids.push(def.id);
        sim.add_npc(def);
    }

    // 1. Execute offscreen raid #1 to completion / partial progression and persist to SaveEngine.
    let raid_1_id = EntityUuid::from_seed_and_index(5050, 900);
    sim.start_raid(ActiveRaidState::new(
        raid_1_id,
        raiders,
        Some(settlers),
        settlement_id,
        Some(building_id),
        attacker_ids.clone(),
        defender_ids.clone(),
        3,
    ));
    for _ in 0..3 {
        sim.step(1.0);
    }

    let raid_1 = sim.active_raids.get(&raid_1_id).ok_or("missing raid_1")?;
    assert!(raid_1.ammo_expended > 0, "Raid must expend ammo");
    assert!(
        !raid_1.damaged_parts.is_empty(),
        "Raid must damage structural parts"
    );

    // Persist damaged building parts & chunk delta into SQLite+Zstd SaveEngine.
    let dir = tempdir()?;
    let db_path = dir.path().join("raid_world.aurex_save.db");
    {
        let mut save = SaveEngine::open_or_create(&db_path)?;
        let building_state = &sim
            .settlements
            .get(&settlement_id)
            .ok_or("missing settlement")?
            .buildings[0];
        for part in &building_state.structural_parts {
            save.upsert_structural_damage(
                building_id,
                part.part_id,
                part.health,
                part.destroyed,
                &serde_json::to_string(part)?,
            )?;
        }
        save.save_chunk_delta(ChunkCoord::new(1, 0), true, b"raid_damage_chunk_state")?;
    }
    let reopened = SaveEngine::open_or_create(&db_path)?;
    assert!(reopened.verify_integrity()?);
    let persisted_parts = reopened.load_structural_damage(building_id)?;
    assert_eq!(persisted_parts.len(), 2);
    assert!(persisted_parts.iter().any(|p| p.health < 140.0));

    // 2. Start raid #2 with fresh living defenders/attackers, resolve 1 round offscreen,
    //    then approach mid-raid -> promote_to_active_3d.
    let mut attacker_ids_2 = Vec::new();
    let mut defender_ids_2 = Vec::new();
    for i in 0..3u64 {
        let mut att = make_npc_from_entity(
            EntityUuid::from_seed_and_index(5050, 300 + i),
            format!("RaiderSquadB_{i}"),
            SpeciesId::new("human"),
            [115.0 + i as f32, 0.0, 75.0],
            &NpcTemplate::default(),
        );
        att.faction = Some(raiders);
        att.max_health = 250.0;
        att.health = 250.0;
        att.inventory.insert("ammo".to_string(), 15);
        attacker_ids_2.push(att.id);
        sim.add_npc(att);

        let mut def = make_npc_from_entity(
            EntityUuid::from_seed_and_index(5050, 400 + i),
            format!("GuardSquadB_{i}"),
            SpeciesId::new("human"),
            [121.0 + i as f32, 0.0, 81.0],
            &NpcTemplate::default(),
        );
        def.faction = Some(settlers);
        def.max_health = 250.0;
        def.health = 250.0;
        def.inventory.insert("ammo".to_string(), 15);
        defender_ids_2.push(def.id);
        sim.add_npc(def);
    }

    let raid_2_id = EntityUuid::from_seed_and_index(5050, 901);
    sim.start_raid(ActiveRaidState::new(
        raid_2_id,
        raiders,
        Some(settlers),
        settlement_id,
        Some(building_id),
        attacker_ids_2,
        defender_ids_2,
        4,
    ));
    sim.step(1.0);
    let mid_state = sim.active_raids.get(&raid_2_id).ok_or("missing raid_2")?;
    assert!(mid_state.active);
    assert!(!mid_state.promoted_to_3d);

    let mut ecs = AurexWorld::new();
    let promoted = sim.promote_to_active_3d(&mut ecs, [120.0, 0.0, 80.0])?;
    assert!(!promoted.is_empty());

    let promoted_raid = sim
        .active_raids
        .get(&raid_2_id)
        .ok_or("missing raid_2 after promote")?;
    assert!(promoted_raid.promoted_to_3d);

    // Ensure zero duplicate EntityUuids in AurexWorld after repeat promotion call.
    let before_count = ecs.entity_count();
    let second_call = sim.promote_to_active_3d(&mut ecs, [120.0, 0.0, 80.0])?;
    assert_eq!(ecs.entity_count(), before_count);
    let unique: HashSet<EntityUuid> = second_call.into_iter().collect();
    assert_eq!(unique.len(), before_count);

    Ok(())
}

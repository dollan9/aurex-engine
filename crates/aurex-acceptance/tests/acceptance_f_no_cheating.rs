#![forbid(unsafe_code)]

use aurex_core::{EntityUuid, FactionId, SpeciesId};
use aurex_living_world::{
    BuildingRecord, EmergentWorldRules, LivingWorldSimulation, NpcTemplate, SettlementRecord,
    SoundEmission, WorldSimEvent, make_npc_from_entity,
};

#[test]
fn acceptance_f_no_cheating_perception_concealed_base() -> Result<(), Box<dyn std::error::Error>> {
    let mut sim = LivingWorldSimulation::new(6060, EmergentWorldRules::default());
    assert!(!sim.rules.omniscient_player_knowledge);

    let player_faction = FactionId(EntityUuid::from_seed_and_index(6060, 9001).0);
    let hidden_base_id = EntityUuid::from_seed_and_index(6060, 1);
    let mut hidden_bldg = BuildingRecord::new(
        hidden_base_id,
        "CamouflagedBunker",
        [50.0, 0.0, 0.0],
        Vec::new(),
        0,
    );
    hidden_bldg.is_concealed = true;
    hidden_bldg.stealth_factor = 0.98; // stealth >= 0.95 triggers terrain/wall occlusion in offscreen sim

    let mut player_settlement = SettlementRecord::new(
        EntityUuid::from_seed_and_index(6060, 2),
        "Hidden Shelter",
        Some(player_faction),
        [50.0, 0.0, 0.0],
    );
    player_settlement.buildings.push(hidden_bldg);
    sim.add_settlement(player_settlement);

    let scout_id = EntityUuid::from_seed_and_index(6060, 10);
    let mut scout = make_npc_from_entity(
        scout_id,
        "PatrolScout",
        SpeciesId::new("human"),
        [35.0, 0.0, 0.0],
        &NpcTemplate::default(),
    );
    scout.perception_vision_m = 45.0;
    scout.perception_hearing_m = 40.0;
    // Walk right past without emitting noise or uncovering camouflage.
    scout.destination = Some([70.0, 0.0, 0.0]);
    sim.add_npc(scout);

    for _ in 0..8 {
        sim.step(1.0);
    }

    assert!(
        !sim.event_history
            .iter()
            .any(|e| matches!(e, WorldSimEvent::BaseDiscovered { .. })),
        "Patrol walking past quiet, concealed/occluded base must NOT magically discover it"
    );
    let patrol = sim.npcs.get(&scout_id).ok_or("missing scout")?;
    assert!(!patrol.knowledge.knows_base(hidden_base_id));

    // Now reveal base camouflage AND have scout look straight toward it in daylight -> must discover via LoS.
    if let Some(s) = sim
        .settlements
        .get_mut(&EntityUuid::from_seed_and_index(6060, 2))
    {
        s.buildings[0].stealth_factor = 0.1;
    }
    if let Some(npc) = sim.npcs.get_mut(&scout_id) {
        npc.position = [40.0, 0.0, 0.0];
        npc.destination = None;
        npc.facing_yaw_rad = 0.0; // Facing +X toward [50.0, 0.0, 0.0]
    }
    sim.emit_sound(SoundEmission {
        source_id: Some(hidden_base_id),
        position: [50.0, 0.0, 0.0],
        decibels: 72.0,
        tag: "generator_hum".to_string(),
        is_base_activity: true,
        age_seconds: 0.0,
    });
    sim.step(0.5);

    assert!(
        sim.event_history.iter().any(|e| matches!(
            e,
            WorldSimEvent::BaseDiscovered { base_id, .. } if *base_id == hidden_base_id
        )),
        "Unoccluded base with LoS/noise clue must be discovered through normal sensory perception"
    );
    let updated_patrol = sim.npcs.get(&scout_id).ok_or("missing scout")?;
    assert!(updated_patrol.knowledge.knows_base(hidden_base_id));

    Ok(())
}

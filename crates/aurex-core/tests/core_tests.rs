#![forbid(unsafe_code)]

use aurex_core::{
    AuthorityState, AuthorityToken, ChunkCoord, DeterministicRng, EntityUuid, LodHysteresisConfig,
    SimulationClock, SimulationLod, StructuralPartId,
};

#[test]
fn deterministic_entity_ids_and_structural_parts_are_stable() {
    let a = EntityUuid::from_seed_and_index(42, 100);
    let b = EntityUuid::from_seed_and_index(42, 100);
    let c = EntityUuid::from_seed_and_index(42, 101);
    assert_eq!(a, b);
    assert_ne!(a, c);

    let wall_a = StructuralPartId::from_building_and_slot(a, 7, "north_wall");
    let wall_b = StructuralPartId::from_building_and_slot(a, 7, "north_wall");
    let door = StructuralPartId::from_building_and_slot(a, 8, "front_door");
    assert_eq!(wall_a, wall_b);
    assert_ne!(wall_a, door);
}

#[test]
fn deterministic_rng_roundtrips_via_serde() {
    let mut rng_a = DeterministicRng::from_seed(987_654_321);
    for _ in 0..25 {
        let _ = rng_a.next_u64();
    }
    let snapshot = serde_json::to_string(&rng_a);
    assert!(snapshot.is_ok());
    let mut rng_b: DeterministicRng = match snapshot.and_then(|s| serde_json::from_str(&s)) {
        Ok(val) => val,
        Err(err) => unreachable!("serde roundtrip failed: {err}"),
    };
    for _ in 0..50 {
        assert_eq!(rng_a.next_u64(), rng_b.next_u64());
    }
}

#[test]
fn simulation_lod_hysteresis_and_single_authority_invariant() {
    let cfg = LodHysteresisConfig::default();
    assert_eq!(
        cfg.evaluate(SimulationLod::Lod0Full3D, 90.0),
        SimulationLod::Lod0Full3D
    );
    assert_eq!(
        cfg.evaluate(SimulationLod::Lod0Full3D, 110.0),
        SimulationLod::Lod1Reduced
    );
    assert_eq!(
        cfg.evaluate(SimulationLod::Lod1Reduced, 90.0),
        SimulationLod::Lod1Reduced
    );
    assert_eq!(
        cfg.evaluate(SimulationLod::Lod1Reduced, 75.0),
        SimulationLod::Lod0Full3D
    );

    let mut token = AuthorityToken::default();
    assert_eq!(token.state, AuthorityState::BackgroundDataSim);
    assert!(token.promote_to_active_3d());
    assert!(!token.promote_to_active_3d());
    assert_eq!(token.state, AuthorityState::ActiveRuntime3D);
    assert!(token.demote_to_background(SimulationLod::Lod3GroupPool));
    assert_eq!(token.lod, SimulationLod::Lod3GroupPool);
}

#[test]
fn simulation_clock_and_chunk_coords_behave_consistently() {
    let mut clock = SimulationClock::with_fixed_dt(0.5);
    let steps = clock.advance_seconds(3600.0);
    assert_eq!(steps, 7200);
    assert!((clock.hour_of_day() - 1.0).abs() < 1e-6);

    let c1 = ChunkCoord::from_world_pos(-1.0, 64.5, 64.0);
    assert_eq!(c1.x, -1);
    assert_eq!(c1.z, 1);
}

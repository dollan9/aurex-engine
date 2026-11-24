#![forbid(unsafe_code)]

use aurex_core::EntityUuid;
use aurex_gameplay::{
    AbilitySpec, AbilitySystem, GravityMode, GravityZone, PortalLink, ResourcePoolSet,
    ResourcePoolSpec, SpatialZoneSystem,
};

#[test]
fn resource_pools_and_ability_cooldowns_work() -> aurex_core::EngineResult<()> {
    let caster = EntityUuid::new();
    let mut pools = ResourcePoolSet::default();
    pools.define_pool(ResourcePoolSpec::new("mana", 30.0, 100.0, 5.0));

    let mut abilities = AbilitySystem::default();
    abilities.register_ability(AbilitySpec {
        id: "fireball".into(),
        name: "Fireball".into(),
        resource_id: "mana".into(),
        cost: 20.0,
        cooldown_secs: 2.5,
        power: 75.0,
        range_m: 30.0,
    });

    let power = abilities.try_activate(caster, "fireball", &mut pools)?;
    assert!((power - 75.0).abs() < 0.001);
    assert!((pools.pools["mana"].current - 10.0).abs() < 0.001);
    assert!(
        abilities
            .try_activate(caster, "fireball", &mut pools)
            .is_err()
    );

    abilities.tick_cooldowns(3.0);
    pools.tick_regen(3.0);
    assert!((pools.pools["mana"].current - 25.0).abs() < 0.001);
    let second = abilities.try_activate(caster, "fireball", &mut pools)?;
    assert!((second - 75.0).abs() < 0.001);
    Ok(())
}

#[test]
fn spatial_zones_gravity_modes_and_portals_work() {
    let mut zones = SpatialZoneSystem::default();
    zones.add_gravity_zone(GravityZone {
        id: "space_bay".into(),
        min: [-10.0, -10.0, -10.0],
        max: [10.0, 10.0, 10.0],
        priority: 1,
        mode: GravityMode::ZeroG,
    });
    zones.add_gravity_zone(GravityZone {
        id: "planet_core".into(),
        min: [50.0, -50.0, -50.0],
        max: [150.0, 50.0, 50.0],
        priority: 2,
        mode: GravityMode::RadialPlanet {
            center: [100.0, 0.0, 0.0],
            surface_gravity: 12.0,
        },
    });
    zones.add_portal(PortalLink {
        id: "warp_a".into(),
        source_pos: [0.0, 0.0, 0.0],
        source_radius: 2.0,
        dest_pos: [100.0, 10.0, 0.0],
        dest_yaw_deg: 90.0,
        bidirectional: true,
    });

    assert_eq!(zones.evaluate_gravity_at([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
    assert_eq!(
        zones.evaluate_gravity_at([0.0, 40.0, 0.0]),
        [0.0, -9.81, 0.0]
    );
    let radial = zones.evaluate_gravity_at([110.0, 0.0, 0.0]);
    assert!((radial[0] + 12.0).abs() < 0.001);
    assert_eq!(
        zones.try_traverse_portal([0.5, 0.0, 0.0]),
        Some(([100.0, 10.0, 0.0], 90.0))
    );
    assert_eq!(
        zones.try_traverse_portal([100.5, 10.0, 0.0]),
        Some(([0.0, 0.0, 0.0], 270.0))
    );
}

#![forbid(unsafe_code)]

use aurex_core::{EngineResult, EntityUuid, FactionId, SpeciesId};
use aurex_ecs::{AurexWorld, PropertyValue, Transform3D};
use aurex_gameplay::{
    AbilitySpec, AbilitySystem, GravityMode, GravityZone, PortalLink, ResourcePoolSet,
    ResourcePoolSpec, SpatialZoneSystem,
};
use aurex_living_world::{
    BuildingPopulationSlot, BuildingRecord, EmergentWorldRules, FactionRecord,
    LivingWorldSimulation, NpcTemplate, SettlementRecord, TrustDeedKind, make_npc_from_entity,
};
use aurex_rendering::{AurexGpuRenderer, CameraMode, CameraProjection, RenderMode, ViewportCamera};
use aurex_scripting::{
    BlueprintGraph, BlueprintNode, BlueprintNodeKind, BlueprintPin, BlueprintValue, BlueprintVm,
    PinDirection, PinType,
};
use aurex_world::{AtmosphereSystem, DungeonGenerator, Spline3D, SplineSystem, WeatherKind};
use std::collections::BTreeMap;

#[test]
fn acceptance_j_future_genres_blueprints2_living_world_and_gpu_instancing() -> EngineResult<()> {
    // 1. Universal Blueprints 2.0 (loops, DoOnce, resources, teleport, messaging)
    let mut world = AurexWorld::new();
    let actor = world.spawn_named("PlayerAvatar", Transform3D::default());
    let mut vm = BlueprintVm::new();
    let mut bp = BlueprintGraph::new("GameplayLoop");
    bp.variables
        .insert("energy".into(), BlueprintValue::Float(100.0));
    bp.add_node(BlueprintNode {
        id: "begin".into(),
        title: "BeginPlay".into(),
        kind: BlueprintNodeKind::EventBeginPlay,
        position: [0.0, 0.0],
        pins: vec![BlueprintPin {
            name: "exec_out".into(),
            direction: PinDirection::Output,
            pin_type: PinType::Exec,
            default_value: None,
        }],
        config: BTreeMap::new(),
    });
    bp.add_node(BlueprintNode {
        id: "for_loop".into(),
        title: "ForLoop".into(),
        kind: BlueprintNodeKind::ForLoop,
        position: [140.0, 0.0],
        pins: vec![
            BlueprintPin {
                name: "exec_in".into(),
                direction: PinDirection::Input,
                pin_type: PinType::Exec,
                default_value: None,
            },
            BlueprintPin {
                name: "loop_body".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Exec,
                default_value: None,
            },
            BlueprintPin {
                name: "completed".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Exec,
                default_value: None,
            },
        ],
        config: BTreeMap::from([
            ("first_index".into(), BlueprintValue::Int(0)),
            ("last_index".into(), BlueprintValue::Int(3)),
        ]),
    });
    bp.add_node(BlueprintNode {
        id: "spend".into(),
        title: "SpendEnergy".into(),
        kind: BlueprintNodeKind::CheckAndSpendResource,
        position: [300.0, -30.0],
        pins: vec![
            BlueprintPin {
                name: "exec_in".into(),
                direction: PinDirection::Input,
                pin_type: PinType::Exec,
                default_value: None,
            },
            BlueprintPin {
                name: "true".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Exec,
                default_value: None,
            },
        ],
        config: BTreeMap::from([
            ("resource".into(), BlueprintValue::String("energy".into())),
            ("amount".into(), BlueprintValue::Float(15.0)),
        ]),
    });
    bp.add_node(BlueprintNode {
        id: "once".into(),
        title: "DoOnce".into(),
        kind: BlueprintNodeKind::DoOnce,
        position: [460.0, -30.0],
        pins: vec![
            BlueprintPin {
                name: "exec_in".into(),
                direction: PinDirection::Input,
                pin_type: PinType::Exec,
                default_value: None,
            },
            BlueprintPin {
                name: "exec_out".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Exec,
                default_value: None,
            },
        ],
        config: BTreeMap::new(),
    });
    bp.add_node(BlueprintNode {
        id: "msg".into(),
        title: "SendBlueprintMessage".into(),
        kind: BlueprintNodeKind::SendBlueprintMessage,
        position: [620.0, -30.0],
        pins: vec![
            BlueprintPin {
                name: "exec_in".into(),
                direction: PinDirection::Input,
                pin_type: PinType::Exec,
                default_value: None,
            },
            BlueprintPin {
                name: "exec_out".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Exec,
                default_value: None,
            },
        ],
        config: BTreeMap::from([("channel".into(), BlueprintValue::String("shield_up".into()))]),
    });
    bp.add_node(BlueprintNode {
        id: "tp".into(),
        title: "TeleportEntity".into(),
        kind: BlueprintNodeKind::TeleportEntity,
        position: [300.0, 90.0],
        pins: vec![
            BlueprintPin {
                name: "exec_in".into(),
                direction: PinDirection::Input,
                pin_type: PinType::Exec,
                default_value: None,
            },
            BlueprintPin {
                name: "exec_out".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Exec,
                default_value: None,
            },
        ],
        config: BTreeMap::from([("position".into(), BlueprintValue::Vec3([4.0, 2.0, -6.0]))]),
    });
    bp.connect("begin", "exec_out", "for_loop", "exec_in")?;
    bp.connect("for_loop", "loop_body", "spend", "exec_in")?;
    bp.connect("spend", "true", "once", "exec_in")?;
    bp.connect("once", "exec_out", "msg", "exec_in")?;
    bp.connect("for_loop", "completed", "tp", "exec_in")?;
    vm.execute_event(
        &mut bp,
        &BlueprintNodeKind::EventBeginPlay,
        Some(actor),
        &mut world,
    )?;
    assert_eq!(
        bp.variables.get("energy"),
        Some(&BlueprintValue::Float(40.0))
    );
    assert_eq!(vm.message_queue.len(), 1);

    // 2. ResourcePoolSet + AbilitySystem + SpatialZoneSystem
    let mut pools = ResourcePoolSet::default();
    pools.define_pool(ResourcePoolSpec::new("mana", 40.0, 100.0, 4.0));
    let mut abilities = AbilitySystem::default();
    abilities.register_ability(AbilitySpec {
        id: "blink".into(),
        name: "Blink".into(),
        resource_id: "mana".into(),
        cost: 25.0,
        cooldown_secs: 2.0,
        power: 15.0,
        range_m: 15.0,
    });
    let dmg = abilities.try_activate(actor, "blink", &mut pools)?;
    assert!((dmg - 15.0).abs() < 1e-4);
    assert!(abilities.try_activate(actor, "blink", &mut pools).is_err());

    let mut zones = SpatialZoneSystem::default();
    zones.add_gravity_zone(GravityZone {
        id: "orbit".into(),
        min: [-20.0, 10.0, -20.0],
        max: [20.0, 50.0, 20.0],
        priority: 1,
        mode: GravityMode::ZeroG,
    });
    zones.add_portal(PortalLink {
        id: "gate_1".into(),
        source_pos: [4.0, 2.0, -6.0],
        source_radius: 2.5,
        dest_pos: [50.0, 1.0, 0.0],
        dest_yaw_deg: 180.0,
        bidirectional: true,
    });
    assert_eq!(zones.evaluate_gravity_at([0.0, 25.0, 0.0]), [0.0, 0.0, 0.0]);
    assert_eq!(
        zones.try_traverse_portal([4.0, 2.0, -6.0]),
        Some(([50.0, 1.0, 0.0], 180.0))
    );

    // 3. Spline3D, DungeonGenerator & AtmosphereSystem
    let mut splines = SplineSystem::default();
    let s = Spline3D::new(
        "track",
        vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 5.0, 10.0]],
        false,
    );
    assert!(s.arc_length(16) > 10.0);
    splines.insert(s);
    let dungeon = DungeonGenerator::generate(77, 5, [48, 48]);
    assert_eq!(dungeon.rooms.len(), 5);
    assert_eq!(dungeon.corridors.len(), 4);
    let mut atmo = AtmosphereSystem {
        time_of_day_hours: 12.0,
        weather: WeatherKind::Clear,
        ..AtmosphereSystem::default()
    };
    assert!(atmo.ambient_intensity() > 0.7);
    atmo.weather = WeatherKind::Storm;
    assert!(atmo.ambient_intensity() < 0.6);

    // 4. Deepened Living World mechanics
    let mut sim = LivingWorldSimulation::new(1234, EmergentWorldRules::default());
    let tpl = NpcTemplate::default();
    let player_id = EntityUuid::from_seed_and_index(12, 1);
    let npc1_id = EntityUuid::from_seed_and_index(12, 2);
    let npc2_id = EntityUuid::from_seed_and_index(12, 3);
    let faction_id = FactionId::new();
    let mut f = FactionRecord::new(faction_id, "Vanguard", "Order");
    f.leader = Some(npc1_id);
    sim.add_faction(f);

    let mut n1 = make_npc_from_entity(
        npc1_id,
        "Lira",
        SpeciesId::new("human"),
        [0.0, 0.0, 0.0],
        &tpl,
    );
    n1.faction = Some(faction_id);
    let mut n2 = make_npc_from_entity(
        npc2_id,
        "Kael",
        SpeciesId::new("human"),
        [2.0, 0.0, 0.0],
        &tpl,
    );
    n2.faction = Some(faction_id);
    sim.add_npc(n1);
    sim.add_npc(n2);

    sim.record_trust_interaction(player_id, npc1_id, TrustDeedKind::Fed);
    assert!(sim.record_trust_interaction(player_id, npc1_id, TrustDeedKind::Rescued));
    assert!(sim.form_partnership(npc1_id, npc2_id, 0.85));
    let child_id = sim
        .spawn_offspring(npc1_id, npc2_id, "Milo")
        .ok_or_else(|| aurex_core::EngineError::validation("missing child"))?;
    sim.advance_year_aging(2);
    assert_eq!(sim.npcs.get(&child_id).map(|n| n.age), Some(2));

    let s1 = EntityUuid::from_seed_and_index(12, 10);
    let s2 = EntityUuid::from_seed_and_index(12, 11);
    let b_id = EntityUuid::from_seed_and_index(12, 12);
    let mut st1 = SettlementRecord::new(s1, "Haven", Some(faction_id), [0.0, 0.0, 0.0]);
    let mut bld = BuildingRecord::new(b_id, "Clinic", [20.0, 0.0, 20.0], Vec::new(), 2);
    bld.add_population_slot(BuildingPopulationSlot::new(SpeciesId::new("human"), 2, 4));
    st1.buildings.push(bld);
    sim.add_settlement(st1);
    sim.add_settlement(SettlementRecord::new(
        s2,
        "Outpost",
        Some(faction_id),
        [150.0, 0.0, 0.0],
    ));

    let caravan_id = sim.commission_caravan(
        faction_id,
        s1,
        s2,
        vec![npc2_id],
        BTreeMap::from([("meds".into(), 5)]),
    )?;
    if let Some(n1m) = sim.npcs.get_mut(&npc1_id) {
        n1m.alive = false;
    }
    assert_eq!(sim.resolve_faction_succession(faction_id), Some(npc2_id));
    let awakened = sim.awaken_dormant_in_building(s1, b_id, 1);
    assert_eq!(awakened.len(), 1);
    if let Some(n2m) = sim.npcs.get_mut(&npc2_id) {
        n2m.alive = false;
    }
    sim.step(1.0);
    assert!(sim.caravans.get(&caravan_id).is_some_and(|c| !c.alive));

    // 5. GPU hardware instanced batching check
    let mut renderer = AurexGpuRenderer::new_headless()?;
    let mut render_world = AurexWorld::new();
    for i in 0..24 {
        let e = render_world.spawn_named(
            format!("InstCube_{i}"),
            Transform3D::from_translation(
                (i % 6) as f32 * 2.0 - 5.0,
                0.5,
                (i / 6) as f32 * 2.0 - 3.0,
            ),
        );
        render_world.add_component(e, "aurex.mesh_renderer")?;
        render_world.set_property(
            e,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: "cube".into(),
                variants: vec!["cube".into()],
            },
        )?;
    }
    let mut cam = ViewportCamera {
        position: [0.0, 8.0, 16.0],
        mode: CameraMode::FreeFly,
        projection: CameraProjection::Perspective {
            fov_deg: 60.0,
            near: 0.1,
            far: 200.0,
        },
        ..ViewportCamera::default()
    };
    cam.look_at([0.0, 0.5, 0.0]);
    let (_, stats) = renderer.render_world_to_rgba(
        &render_world,
        None,
        &cam,
        RenderMode::Lit,
        &[],
        None,
        320,
        180,
    )?;
    assert!(stats.instances_drawn >= 24);
    assert!(
        stats.instanced_batches <= 4,
        "Expected batched instanced draw calls <= 4, got {}",
        stats.instanced_batches
    );

    Ok(())
}

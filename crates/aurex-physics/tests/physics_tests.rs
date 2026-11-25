#![forbid(unsafe_code)]

use aurex_core::{EngineResult, EntityUuid};
use aurex_ecs::{AurexWorld, PropertyValue, Transform3D};
use aurex_physics::{
    BodyKind, ColliderShapeDesc, PhysicsBodyDesc, PhysicsWorld, RagdollLimbDesc, VehicleRigConfig,
};

#[test]
fn gravity_fall_onto_static_ground_floor() -> EngineResult<()> {
    let mut physics = PhysicsWorld::new([0.0, -9.81, 0.0]);

    let floor_id = EntityUuid::new();
    let box_id = EntityUuid::new();

    physics.register_body(
        floor_id,
        [0.0, -0.5, 0.0],
        PhysicsBodyDesc {
            kind: BodyKind::Static,
            ..PhysicsBodyDesc::default()
        },
        ColliderShapeDesc::Box {
            half_extents: [25.0, 0.5, 25.0],
        },
    )?;

    physics.register_body(
        box_id,
        [0.0, 5.0, 0.0],
        PhysicsBodyDesc {
            kind: BodyKind::Dynamic,
            mass: 2.0,
            restitution: 0.0,
            ..PhysicsBodyDesc::default()
        },
        ColliderShapeDesc::Box {
            half_extents: [0.5, 0.5, 0.5],
        },
    )?;

    for _ in 0..120 {
        physics.step(1.0 / 60.0);
    }

    let pos = physics.get_position(box_id);
    assert!(pos.is_some());
    if let Some(p) = pos {
        assert!(p[1] < 4.5, "expected box to fall from y=5.0, got {}", p[1]);
        assert!(
            (p[1] - 0.5).abs() < 0.15,
            "expected box to rest near y=0.5 on floor top y=0.0, got {}",
            p[1]
        );
    }
    Ok(())
}

#[test]
fn raycast_hit_detection() -> EngineResult<()> {
    let mut physics = PhysicsWorld::new([0.0, -9.81, 0.0]);
    let target_id = EntityUuid::new();

    physics.register_body(
        target_id,
        [0.0, 0.0, -5.0],
        PhysicsBodyDesc {
            kind: BodyKind::Static,
            ..PhysicsBodyDesc::default()
        },
        ColliderShapeDesc::Box {
            half_extents: [1.0, 1.0, 1.0],
        },
    )?;

    let hit = physics.raycast([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], 20.0);
    assert!(hit.is_some());
    if let Some(h) = hit {
        assert_eq!(h.entity, Some(target_id));
        assert!((h.distance - 4.0).abs() < 0.01);
        assert!((h.point[2] - (-4.0)).abs() < 0.01);
        assert!((h.normal[2] - 1.0).abs() < 0.01);
    }

    let miss = physics.raycast([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 20.0);
    assert!(miss.is_none());

    let short_miss = physics.raycast([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], 3.0);
    assert!(short_miss.is_none());
    Ok(())
}

#[test]
fn physics_lod_sleeps_distant_bodies() -> EngineResult<()> {
    let mut physics = PhysicsWorld::new([0.0, -9.81, 0.0]);
    let near_id = EntityUuid::new();
    let far_id = EntityUuid::new();

    physics.register_body(
        near_id,
        [2.0, 10.0, 0.0],
        PhysicsBodyDesc::default(),
        ColliderShapeDesc::Sphere { radius: 0.5 },
    )?;
    physics.register_body(
        far_id,
        [200.0, 10.0, 0.0],
        PhysicsBodyDesc::default(),
        ColliderShapeDesc::Sphere { radius: 0.5 },
    )?;

    assert_eq!(physics.active_body_count, 2);
    assert_eq!(physics.sleeping_count, 0);

    physics.apply_physics_lod([0.0, 0.0, 0.0], 50.0);

    assert_eq!(physics.active_body_count, 1);
    assert_eq!(physics.sleeping_count, 1);
    assert_eq!(physics.is_sleeping(near_id), Some(false));
    assert_eq!(physics.is_sleeping(far_id), Some(true));

    for _ in 0..30 {
        physics.step(1.0 / 60.0);
    }

    let near_pos = physics.get_position(near_id);
    let far_pos = physics.get_position(far_id);
    assert!(near_pos.is_some());
    assert!(far_pos.is_some());
    if let (Some(near_p), Some(far_p)) = (near_pos, far_pos) {
        assert!(near_p[1] < 9.5, "near body should fall under gravity");
        assert!(
            (far_p[1] - 10.0).abs() < 0.001,
            "far sleeping body should remain stationary at y=10.0, got {}",
            far_p[1]
        );
    }

    // Moving focus near the far body wakes it up.
    physics.apply_physics_lod([200.0, 10.0, 0.0], 50.0);
    assert_eq!(physics.is_sleeping(far_id), Some(false));

    // Stepping lets it fall, then moving focus away again puts an already-stepped body to sleep.
    physics.step(1.0 / 60.0);
    physics.apply_physics_lod([0.0, 0.0, 0.0], 50.0);
    assert_eq!(physics.is_sleeping(far_id), Some(true));
    let frozen_pos = physics.get_position(far_id);
    for _ in 0..10 {
        physics.step(1.0 / 60.0);
    }
    assert_eq!(physics.get_position(far_id), frozen_pos);
    Ok(())
}

#[test]
fn ecs_sync_trigger_vehicle_and_ragdoll() -> EngineResult<()> {
    let mut ecs = AurexWorld::new();
    let floor_uuid = ecs.spawn_named("Floor", Transform3D::from_translation(0.0, -0.5, 0.0));
    ecs.add_component(floor_uuid, "aurex.rigid_body")?;
    ecs.set_property(
        floor_uuid,
        "aurex.rigid_body",
        "body_type",
        PropertyValue::Enum {
            selected: "static".to_string(),
            variants: vec![
                "dynamic".to_string(),
                "static".to_string(),
                "kinematic".to_string(),
            ],
        },
    )?;
    ecs.add_component(floor_uuid, "aurex.collider")?;
    ecs.set_property(
        floor_uuid,
        "aurex.collider",
        "half_extents",
        PropertyValue::Vec3([30.0, 0.5, 30.0]),
    )?;

    let actor_uuid = ecs.spawn_named("Actor", Transform3D::from_translation(0.0, 3.0, 0.0));
    ecs.add_component(actor_uuid, "aurex.rigid_body")?;
    ecs.add_component(actor_uuid, "aurex.collider")?;

    let mut physics = PhysicsWorld::new([0.0, -9.81, 0.0]);
    physics.sync_from_ecs(&ecs);
    assert_eq!(physics.body_count(), 2);

    // Register a sensor trigger below the actor.
    let trigger_uuid = EntityUuid::new();
    physics.register_body(
        trigger_uuid,
        [0.0, 1.5, 0.0],
        PhysicsBodyDesc {
            kind: BodyKind::Static,
            is_trigger: true,
            ..PhysicsBodyDesc::default()
        },
        ColliderShapeDesc::Box {
            half_extents: [2.0, 0.5, 2.0],
        },
    )?;

    let mut saw_trigger = false;
    for _ in 0..60 {
        physics.step(1.0 / 60.0);
        for ev in physics.trigger_events() {
            if ev.trigger_entity == trigger_uuid && ev.other_entity == actor_uuid {
                saw_trigger = true;
            }
        }
    }
    assert!(saw_trigger, "expected actor to overlap trigger zone");

    physics.sync_to_ecs(&mut ecs);
    if let Some(ent) = ecs.identities.get_entity(actor_uuid)
        && let Some(tf) = ecs.world.get::<Transform3D>(ent)
    {
        assert!(tf.position[1] < 2.5);
    }

    // Vehicle 4-wheel suspension test on static floor.
    let chassis_id = EntityUuid::new();
    physics.register_body(
        chassis_id,
        [10.0, 0.65, 0.0],
        PhysicsBodyDesc {
            kind: BodyKind::Dynamic,
            mass: 1200.0,
            ..PhysicsBodyDesc::default()
        },
        ColliderShapeDesc::Box {
            half_extents: [0.9, 0.3, 1.8],
        },
    )?;
    let rig = VehicleRigConfig::standard(chassis_id);
    let contacts = physics.step_vehicle_suspension(&rig, 1.0 / 60.0)?;
    assert!(
        contacts
            .iter()
            .all(|c| c.grounded && c.suspension_force > 0.0)
    );

    // Ragdoll articulated chain test.
    let limbs = [
        RagdollLimbDesc {
            entity: EntityUuid::new(),
            offset: [0.0, 0.0, 0.0],
            collider: ColliderShapeDesc::Capsule {
                half_height: 0.25,
                radius: 0.15,
            },
            mass: 12.0,
            swing_limit_rad: 0.7,
        },
        RagdollLimbDesc {
            entity: EntityUuid::new(),
            offset: [0.0, -0.5, 0.0],
            collider: ColliderShapeDesc::Capsule {
                half_height: 0.2,
                radius: 0.1,
            },
            mass: 5.0,
            swing_limit_rad: 1.0,
        },
    ];
    let spawned = physics.spawn_ragdoll_chain([0.0, 4.0, 10.0], &limbs)?;
    assert_eq!(spawned.len(), 2);
    physics.apply_impulse(spawned[0], [10.0, 0.0, 0.0]);
    physics.step(1.0 / 60.0);
    assert!(physics.remove_body(spawned[0]));
    Ok(())
}

#[test]
fn fixed_step_accumulator_clamps_dt_and_caps_substeps() -> EngineResult<()> {
    let mut world = PhysicsWorld::new([0.0, -9.81, 0.0]);
    world.set_fixed_step(1.0 / 60.0, 2);
    let body = EntityUuid::new();
    world.register_body(
        body,
        [0.0, 10.0, 0.0],
        PhysicsBodyDesc::default(),
        ColliderShapeDesc::Sphere { radius: 0.5 },
    )?;

    // Sub-fixed-step dt accumulates without advancing Rapier yet.
    world.step(0.005);
    assert!((world.accumulator() - 0.005).abs() < 1e-6);
    assert_eq!(world.get_position(body), Some([0.0, 10.0, 0.0]));

    // Adding 0.015s crosses one fixed_dt (1/60s) and leaves the remainder.
    world.step(0.015);
    assert!((world.accumulator() - (0.020 - world.fixed_dt())).abs() < 1e-5);
    let pos_after_one = world.get_position(body);
    assert!(pos_after_one.is_some_and(|p| p[1] < 10.0));

    // Large dt spikes are clamped to at most `max_substeps` steps per call.
    let mut clamped = PhysicsWorld::new([0.0, -9.81, 0.0]);
    clamped.set_fixed_step(1.0 / 60.0, 2);
    let clamped_body = EntityUuid::new();
    clamped.register_body(
        clamped_body,
        [0.0, 10.0, 0.0],
        PhysicsBodyDesc::default(),
        ColliderShapeDesc::Sphere { radius: 0.5 },
    )?;
    clamped.step(5.0);

    let mut reference = PhysicsWorld::new([0.0, -9.81, 0.0]);
    reference.set_fixed_step(1.0 / 60.0, 2);
    let ref_body = EntityUuid::new();
    reference.register_body(
        ref_body,
        [0.0, 10.0, 0.0],
        PhysicsBodyDesc::default(),
        ColliderShapeDesc::Sphere { radius: 0.5 },
    )?;
    reference.step(1.0 / 60.0);
    reference.step(1.0 / 60.0);

    assert_eq!(
        clamped.get_position(clamped_body),
        reference.get_position(ref_body)
    );
    Ok(())
}

#[test]
fn sync_from_ecs_cleans_up_despawned_disabled_and_component_removed_bodies() -> EngineResult<()> {
    let mut ecs = AurexWorld::new();
    let floor_uuid = ecs.spawn_named("Floor", Transform3D::from_translation(0.0, -0.5, 0.0));
    ecs.add_component(floor_uuid, "aurex.collider")?;

    let actor_uuid = ecs.spawn_named("Actor", Transform3D::from_translation(0.0, 3.0, 0.0));
    ecs.add_component(actor_uuid, "aurex.rigid_body")?;
    ecs.add_component(actor_uuid, "aurex.collider")?;

    let mut physics = PhysicsWorld::new([0.0, -9.81, 0.0]);
    physics.sync_from_ecs(&ecs);
    assert_eq!(physics.body_count(), 2);
    assert_eq!(physics.active_body_count, 1);

    // Disabling entity removes its physics body.
    if let Some(ent) = ecs.identities.get_entity(actor_uuid)
        && let Some(mut meta) = ecs.world.get_mut::<aurex_ecs::EntityMeta>(ent)
    {
        meta.enabled = false;
    }
    physics.sync_from_ecs(&ecs);
    assert_eq!(physics.body_count(), 1);
    assert_eq!(physics.active_body_count, 0);

    // Re-enabling registers it again.
    if let Some(ent) = ecs.identities.get_entity(actor_uuid)
        && let Some(mut meta) = ecs.world.get_mut::<aurex_ecs::EntityMeta>(ent)
    {
        meta.enabled = true;
    }
    physics.sync_from_ecs(&ecs);
    assert_eq!(physics.body_count(), 2);
    assert_eq!(physics.active_body_count, 1);

    // Removing physics components cleans up body.
    if let Some(ent) = ecs.identities.get_entity(actor_uuid)
        && let Some(mut dyn_comps) = ecs.world.get_mut::<aurex_ecs::DynamicComponents>(ent)
    {
        dyn_comps.remove("aurex.rigid_body");
        dyn_comps.remove("aurex.collider");
    }
    physics.sync_from_ecs(&ecs);
    assert_eq!(physics.body_count(), 1);
    assert_eq!(physics.active_body_count, 0);

    // Despawning the remaining entity cleans up all physics bodies.
    assert!(ecs.despawn(floor_uuid));
    physics.sync_from_ecs(&ecs);
    assert_eq!(physics.body_count(), 0);
    assert_eq!(physics.active_body_count, 0);
    assert_eq!(physics.sleeping_count, 0);
    Ok(())
}

#[test]
fn sync_to_ecs_skips_sleeping_bodies() -> EngineResult<()> {
    let mut ecs = AurexWorld::new();
    let actor_uuid = ecs.spawn_named("Actor", Transform3D::from_translation(0.0, 5.0, 0.0));
    ecs.add_component(actor_uuid, "aurex.rigid_body")?;
    ecs.add_component(actor_uuid, "aurex.collider")?;

    let mut physics = PhysicsWorld::new([0.0, -9.81, 0.0]);
    physics.sync_from_ecs(&ecs);
    physics.step(1.0 / 60.0);

    physics.apply_physics_lod([1000.0, 0.0, 0.0], 10.0);
    assert_eq!(physics.is_sleeping(actor_uuid), Some(true));

    if let Some(ent) = ecs.identities.get_entity(actor_uuid)
        && let Some(mut tf) = ecs.world.get_mut::<Transform3D>(ent)
    {
        tf.position = [42.0, 42.0, 42.0];
    }

    physics.sync_to_ecs(&mut ecs);
    if let Some(ent) = ecs.identities.get_entity(actor_uuid)
        && let Some(tf) = ecs.world.get::<Transform3D>(ent)
    {
        assert_eq!(tf.position, [42.0, 42.0, 42.0]);
    }

    physics.apply_physics_lod([0.0, 5.0, 0.0], 50.0);
    assert_eq!(physics.is_sleeping(actor_uuid), Some(false));
    physics.sync_to_ecs(&mut ecs);
    if let Some(ent) = ecs.identities.get_entity(actor_uuid)
        && let Some(tf) = ecs.world.get::<Transform3D>(ent)
    {
        assert!(tf.position[1] < 5.0);
    }
    Ok(())
}

#[test]
fn o1_body_counts_track_kinematic_lod_impulse_and_natural_sleep() -> EngineResult<()> {
    let mut physics = PhysicsWorld::new([0.0, -9.81, 0.0]);
    let floor_id = EntityUuid::new();
    let dyn_id = EntityUuid::new();
    let kin_id = EntityUuid::new();

    physics.register_body(
        floor_id,
        [0.0, -0.5, 0.0],
        PhysicsBodyDesc {
            kind: BodyKind::Static,
            ..PhysicsBodyDesc::default()
        },
        ColliderShapeDesc::Box {
            half_extents: [10.0, 0.5, 10.0],
        },
    )?;
    physics.register_body(
        dyn_id,
        [100.0, 0.5, 0.0],
        PhysicsBodyDesc::default(),
        ColliderShapeDesc::Box {
            half_extents: [0.5, 0.5, 0.5],
        },
    )?;
    physics.register_body(
        kin_id,
        [0.0, 2.0, 0.0],
        PhysicsBodyDesc {
            kind: BodyKind::Kinematic,
            ..PhysicsBodyDesc::default()
        },
        ColliderShapeDesc::Sphere { radius: 0.5 },
    )?;

    assert_eq!(physics.body_count(), 3);
    assert_eq!(physics.active_body_count, 2);
    assert_eq!(physics.sleeping_count, 0);

    // Stepping once while both dynamic and kinematic bodies are awake preserves active_body_count == 2.
    physics.step(1.0 / 60.0);
    assert_eq!(physics.active_body_count, 2);
    assert_eq!(physics.sleeping_count, 0);

    // LOD puts distant dynamic body to sleep while near kinematic stays active.
    physics.apply_physics_lod([0.0, 2.0, 0.0], 10.0);
    assert_eq!(physics.active_body_count, 1);
    assert_eq!(physics.sleeping_count, 1);

    // Impulse wakes the dynamic body and updates counts in O(1).
    physics.apply_impulse(dyn_id, [0.0, 2.0, 0.0]);
    assert_eq!(physics.active_body_count, 2);
    assert_eq!(physics.sleeping_count, 0);

    // Stepping maintains exact total across Rapier island sleep transitions.
    for _ in 0..180 {
        physics.step(1.0 / 60.0);
    }
    assert_eq!(physics.active_body_count + physics.sleeping_count, 2);

    assert!(physics.remove_body(dyn_id));
    assert!(physics.remove_body(kin_id));
    assert_eq!(physics.active_body_count, 0);
    assert_eq!(physics.sleeping_count, 0);
    Ok(())
}

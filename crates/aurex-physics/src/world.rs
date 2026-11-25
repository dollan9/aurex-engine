#![forbid(unsafe_code)]

use crate::types::{
    BodyKind, ColliderShapeDesc, PhysicsBodyDesc, RagdollLimbDesc, RaycastHit, TriggerOverlapEvent,
    VehicleRigConfig, WheelContact,
};
use aurex_core::{EngineError, EngineResult, EntityUuid};
use aurex_ecs::{AurexWorld, DynamicComponents, EntityMeta, PropertyValue, Transform3D};
use glam::{EulerRot, Quat, Vec3};
use rapier3d::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// Collects sensor overlap events emitted during a Rapier physics step without panicking.
struct TriggerCollector {
    overlaps: Mutex<Vec<(ColliderHandle, ColliderHandle)>>,
}

impl TriggerCollector {
    fn new() -> Self {
        Self {
            overlaps: Mutex::new(Vec::new()),
        }
    }

    fn drain(&self) -> Vec<(ColliderHandle, ColliderHandle)> {
        match self.overlaps.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(poisoned) => std::mem::take(&mut *poisoned.into_inner()),
        }
    }
}

impl EventHandler for TriggerCollector {
    fn handle_collision_event(
        &self,
        _bodies: &RigidBodySet,
        _colliders: &ColliderSet,
        event: CollisionEvent,
        _contact_pair: Option<&ContactPair>,
    ) {
        if let CollisionEvent::Started(h1, h2, flags) = event
            && flags.contains(CollisionEventFlags::SENSOR)
        {
            match self.overlaps.lock() {
                Ok(mut guard) => guard.push((h1, h2)),
                Err(poisoned) => poisoned.into_inner().push((h1, h2)),
            }
        }
    }

    fn handle_contact_force_event(
        &self,
        _dt: Real,
        _bodies: &RigidBodySet,
        _colliders: &ColliderSet,
        _contact_pair: &ContactPair,
        _total_force_magnitude: Real,
    ) {
    }

    fn handle_soft_body_tear_event(&self, _soft_bodies: &SoftBodySet, _event: &SoftBodyTearEvent) {}
}

/// Authoritative 3D Rapier physics world synchronized with `AurexWorld` via `EntityUuid`.
pub struct PhysicsWorld {
    pub active_body_count: usize,
    pub sleeping_count: usize,
    non_fixed_body_count: usize,
    gravity: Vector,
    integration_parameters: IntegrationParameters,
    physics_pipeline: PhysicsPipeline,
    islands: IslandManager,
    broad_phase: BroadPhaseBvh,
    narrow_phase: NarrowPhase,
    bodies: RigidBodySet,
    colliders: ColliderSet,
    impulse_joints: ImpulseJointSet,
    multibody_joints: MultibodyJointSet,
    soft_bodies: SoftBodySet,
    ccd_solver: CCDSolver,
    entity_to_body: HashMap<EntityUuid, RigidBodyHandle>,
    body_to_entity: HashMap<RigidBodyHandle, EntityUuid>,
    entity_to_collider: HashMap<EntityUuid, ColliderHandle>,
    collider_to_entity: HashMap<ColliderHandle, EntityUuid>,
    lod_sleeping: HashSet<EntityUuid>,
    vehicle_compressions: HashMap<EntityUuid, [f32; 4]>,
    trigger_events: Vec<TriggerOverlapEvent>,
    fixed_dt: f32,
    max_substeps: usize,
    accumulator: f32,
}

impl Default for PhysicsWorld {
    fn default() -> Self {
        Self::new([0.0, -9.81, 0.0])
    }
}

impl PhysicsWorld {
    /// Creates a new Rapier3D physics world with the specified gravity vector.
    #[must_use]
    pub fn new(gravity: [f32; 3]) -> Self {
        Self {
            active_body_count: 0,
            sleeping_count: 0,
            non_fixed_body_count: 0,
            gravity: Vector::new(gravity[0], gravity[1], gravity[2]),
            integration_parameters: IntegrationParameters::default(),
            physics_pipeline: PhysicsPipeline::new(),
            islands: IslandManager::new(),
            broad_phase: BroadPhaseBvh::new(),
            narrow_phase: NarrowPhase::new(),
            bodies: RigidBodySet::new(),
            colliders: ColliderSet::new(),
            impulse_joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            soft_bodies: SoftBodySet::new(),
            ccd_solver: CCDSolver::new(),
            entity_to_body: HashMap::new(),
            body_to_entity: HashMap::new(),
            entity_to_collider: HashMap::new(),
            collider_to_entity: HashMap::new(),
            lod_sleeping: HashSet::new(),
            vehicle_compressions: HashMap::new(),
            trigger_events: Vec::new(),
            fixed_dt: 1.0 / 60.0,
            max_substeps: 8,
            accumulator: 0.0,
        }
    }

    /// Returns the world gravity vector.
    #[must_use]
    pub fn gravity(&self) -> [f32; 3] {
        [self.gravity.x, self.gravity.y, self.gravity.z]
    }

    /// Sets the world gravity vector.
    pub fn set_gravity(&mut self, gravity: [f32; 3]) {
        self.gravity = Vector::new(gravity[0], gravity[1], gravity[2]);
    }

    /// Returns the number of registered physics bodies.
    #[must_use]
    pub fn body_count(&self) -> usize {
        self.entity_to_body.len()
    }

    /// Returns whether the specified body is currently sleeping.
    #[must_use]
    pub fn is_sleeping(&self, uuid: EntityUuid) -> Option<bool> {
        let handle = self.entity_to_body.get(&uuid)?;
        self.bodies.get(*handle).map(RigidBody::is_sleeping)
    }

    /// Returns all trigger overlap events emitted during the most recent `step`.
    #[must_use]
    pub fn trigger_events(&self) -> &[TriggerOverlapEvent] {
        &self.trigger_events
    }

    /// Drains and returns all trigger overlap events accumulated so far.
    pub fn drain_trigger_events(&mut self) -> Vec<TriggerOverlapEvent> {
        std::mem::take(&mut self.trigger_events)
    }

    /// Configures deterministic fixed stepping. Invalid values are ignored.
    pub fn set_fixed_step(&mut self, fixed_dt: f32, max_substeps: usize) {
        if fixed_dt.is_finite() && fixed_dt > 0.0 && max_substeps > 0 {
            self.fixed_dt = fixed_dt;
            self.max_substeps = max_substeps;
            self.accumulator = self.accumulator.min(fixed_dt * max_substeps as f32);
        }
    }

    /// Returns the configured fixed simulation timestep in seconds.
    #[must_use]
    pub fn fixed_dt(&self) -> f32 {
        self.fixed_dt
    }

    /// Returns the remaining unconsumed simulation time in the fixed-step accumulator.
    #[must_use]
    pub fn accumulator(&self) -> f32 {
        self.accumulator
    }

    /// Registers a new rigid body and primary collider associated with `uuid`.
    pub fn register_body(
        &mut self,
        uuid: EntityUuid,
        pos: [f32; 3],
        desc: PhysicsBodyDesc,
        collider: ColliderShapeDesc,
    ) -> EngineResult<()> {
        self.register_body_with_rotation(uuid, pos, [0.0, 0.0, 0.0], desc, collider)
    }

    /// Registers a rigid body with an explicit Euler XYZ orientation in radians.
    pub fn register_body_with_rotation(
        &mut self,
        uuid: EntityUuid,
        pos: [f32; 3],
        rotation_axis_angle: [f32; 3],
        desc: PhysicsBodyDesc,
        collider: ColliderShapeDesc,
    ) -> EngineResult<()> {
        if self.entity_to_body.contains_key(&uuid) {
            return Err(EngineError::already_exists(format!(
                "Physics body for entity {uuid} is already registered"
            )));
        }
        validate_collider_shape(&collider)?;
        if !pos.iter().all(|v| v.is_finite()) {
            return Err(EngineError::validation("Body position must be finite"));
        }

        let mut rb_builder = match desc.kind {
            BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind::Static => RigidBodyBuilder::fixed(),
            BodyKind::Kinematic => RigidBodyBuilder::kinematic_position_based(),
        };
        rb_builder = rb_builder
            .translation(Vector::new(pos[0], pos[1], pos[2]))
            .rotation(Vector::new(
                rotation_axis_angle[0],
                rotation_axis_angle[1],
                rotation_axis_angle[2],
            ))
            .gravity_scale(desc.gravity_scale)
            .ccd_enabled(desc.ccd)
            .linear_damping(desc.linear_damping.max(0.0))
            .angular_damping(desc.angular_damping.max(0.0))
            .can_sleep(desc.can_sleep);

        let rb_handle = self.bodies.insert(rb_builder.build());
        if desc.kind != BodyKind::Static {
            self.non_fixed_body_count += 1;
            self.active_body_count += 1;
        }
        let co_builder = build_collider(collider, &desc);
        let co_handle =
            self.colliders
                .insert_with_parent(co_builder.build(), rb_handle, &mut self.bodies);

        self.entity_to_body.insert(uuid, rb_handle);
        self.body_to_entity.insert(rb_handle, uuid);
        self.entity_to_collider.insert(uuid, co_handle);
        self.collider_to_entity.insert(co_handle, uuid);

        if let Some(co) = self.colliders.get(co_handle) {
            let aabb = co.compute_aabb();
            self.broad_phase
                .set_aabb(&self.integration_parameters, co_handle, aabb);
        }
        Ok(())
    }

    /// Removes a physics body and its attached collider from the simulation.
    pub fn remove_body(&mut self, uuid: EntityUuid) -> bool {
        let Some(rb_handle) = self.entity_to_body.remove(&uuid) else {
            return false;
        };
        if let Some(rb) = self.bodies.get(rb_handle)
            && !rb.is_fixed()
        {
            self.non_fixed_body_count = self.non_fixed_body_count.saturating_sub(1);
            if rb.is_sleeping() {
                self.sleeping_count = self.sleeping_count.saturating_sub(1);
            } else {
                self.active_body_count = self.active_body_count.saturating_sub(1);
            }
        }
        self.body_to_entity.remove(&rb_handle);
        let removed_co = self.entity_to_collider.remove(&uuid);
        if let Some(co_handle) = removed_co {
            self.collider_to_entity.remove(&co_handle);
        }
        self.lod_sleeping.remove(&uuid);
        self.vehicle_compressions.remove(&uuid);

        self.bodies.remove(
            rb_handle,
            &mut self.islands,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.soft_bodies,
            true,
        );
        if let Some(co_handle) = removed_co {
            let mut events = Vec::new();
            self.broad_phase.update(
                &self.integration_parameters,
                &self.colliders,
                &self.bodies,
                &[],
                &[co_handle],
                &mut events,
            );
        }
        true
    }

    /// Advances the physics simulation by `dt` seconds and updates broad-phase and body counts.
    pub fn step(&mut self, dt: f32) {
        if !dt.is_finite() || dt < 0.0 {
            return;
        }
        self.accumulator += dt.min(self.fixed_dt * self.max_substeps as f32);
        let mut steps = 0usize;
        self.trigger_events.clear();
        while self.accumulator >= self.fixed_dt && steps < self.max_substeps {
            self.integration_parameters.dt = self.fixed_dt;
            let collector = TriggerCollector::new();

            self.physics_pipeline.step(
                self.gravity,
                &self.integration_parameters,
                &mut self.islands,
                &mut self.broad_phase,
                &mut self.narrow_phase,
                &mut self.bodies,
                &mut self.colliders,
                &mut self.impulse_joints,
                &mut self.multibody_joints,
                &mut self.soft_bodies,
                &mut self.ccd_solver,
                &(),
                &collector,
            );

            for (h1, h2) in collector.drain() {
                let is_h1_sensor = self.colliders.get(h1).is_some_and(Collider::is_sensor);
                let is_h2_sensor = self.colliders.get(h2).is_some_and(Collider::is_sensor);
                let e1 = self.collider_to_entity.get(&h1).copied();
                let e2 = self.collider_to_entity.get(&h2).copied();

                if let (Some(u1), Some(u2)) = (e1, e2) {
                    if is_h1_sensor {
                        self.trigger_events.push(TriggerOverlapEvent {
                            trigger_entity: u1,
                            other_entity: u2,
                        });
                    }
                    if is_h2_sensor {
                        self.trigger_events.push(TriggerOverlapEvent {
                            trigger_entity: u2,
                            other_entity: u1,
                        });
                    }
                }
            }
            self.accumulator -= self.fixed_dt;
            steps += 1;
        }
        if steps > 0 {
            self.sync_counts_from_islands();
        }
    }

    /// Returns the world-space translation of `uuid`, if registered.
    #[must_use]
    pub fn get_position(&self, uuid: EntityUuid) -> Option<[f32; 3]> {
        let handle = self.entity_to_body.get(&uuid)?;
        let rb = self.bodies.get(*handle)?;
        let t = rb.translation();
        Some([t.x, t.y, t.z])
    }

    /// Returns the world-space orientation as Euler YXZ degrees matching `Transform3D`.
    #[must_use]
    pub fn get_rotation_deg(&self, uuid: EntityUuid) -> Option<[f32; 3]> {
        let handle = self.entity_to_body.get(&uuid)?;
        let rb = self.bodies.get(*handle)?;
        let rot = rb.rotation();
        let q = Quat::from_xyzw(rot.x, rot.y, rot.z, rot.w);
        let (y, x, z) = q.to_euler(EulerRot::YXZ);
        Some([x.to_degrees(), y.to_degrees(), z.to_degrees()])
    }

    /// Applies an instantaneous linear impulse to a dynamic rigid body and wakes it up.
    pub fn apply_impulse(&mut self, uuid: EntityUuid, impulse: [f32; 3]) {
        if !impulse.iter().all(|v| v.is_finite()) {
            return;
        }
        let Some(&handle) = self.entity_to_body.get(&uuid) else {
            return;
        };
        if let Some(rb) = self.bodies.get_mut(handle) {
            let was_sleeping = rb.is_sleeping();
            self.lod_sleeping.remove(&uuid);
            rb.apply_impulse(Vector::new(impulse[0], impulse[1], impulse[2]), true);
            if was_sleeping && !rb.is_fixed() {
                self.sleeping_count = self.sleeping_count.saturating_sub(1);
                self.active_body_count += 1;
            }
        }
    }

    /// Casts a ray from `origin` along `dir` up to `max_dist` meters and returns the closest hit.
    #[must_use]
    pub fn raycast(&self, origin: [f32; 3], dir: [f32; 3], max_dist: f32) -> Option<RaycastHit> {
        self.raycast_filtered(origin, dir, max_dist, QueryFilter::default())
    }

    fn raycast_filtered(
        &self,
        origin: [f32; 3],
        dir: [f32; 3],
        max_dist: f32,
        filter: QueryFilter<'_>,
    ) -> Option<RaycastHit> {
        if !max_dist.is_finite() || max_dist <= 0.0 {
            return None;
        }
        let dir_vec = Vec3::from_array(dir);
        let dir_len = dir_vec.length();
        if !dir_len.is_finite() || dir_len <= 1e-6 {
            return None;
        }
        let unit_dir = dir_vec / dir_len;

        let ray = Ray::new(
            Vector::new(origin[0], origin[1], origin[2]),
            Vector::new(unit_dir.x, unit_dir.y, unit_dir.z),
        );
        let qp = self.broad_phase.as_query_pipeline(
            self.narrow_phase.query_dispatcher(),
            &self.bodies,
            &self.colliders,
            filter,
        );
        let (co_handle, hit) = qp.cast_ray_and_get_normal(&ray, max_dist, true)?;
        let toi = hit.time_of_impact;
        let hit_point = Vec3::from_array(origin) + unit_dir * toi;
        let entity = self.collider_to_entity.get(&co_handle).copied();
        Some(RaycastHit {
            entity,
            distance: toi,
            point: hit_point.to_array(),
            normal: [hit.normal.x, hit.normal.y, hit.normal.z],
        })
    }

    /// Registers new ECS physics entities into Rapier and updates kinematic transforms from ECS.
    pub fn sync_from_ecs(&mut self, world: &AurexWorld) {
        let mut seen = HashSet::new();

        for entity_ref in world.world.iter_entities() {
            let Some(meta) = entity_ref.get::<EntityMeta>() else {
                continue;
            };
            seen.insert(meta.uuid);
            let Some(transform) = entity_ref.get::<Transform3D>() else {
                self.remove_body(meta.uuid);
                continue;
            };
            let Some(dyn_comps) = entity_ref.get::<DynamicComponents>() else {
                self.remove_body(meta.uuid);
                continue;
            };

            if !meta.enabled {
                self.remove_body(meta.uuid);
                continue;
            }

            let rb_comp = dyn_comps.get("aurex.rigid_body");
            let col_comp = dyn_comps.get("aurex.collider");
            if rb_comp.is_none() && col_comp.is_none() {
                self.remove_body(meta.uuid);
                continue;
            }

            let body_desc = parse_body_desc(rb_comp, col_comp);
            let shape_desc = parse_collider_desc(col_comp, transform.scale);

            if let Some(&handle) = self.entity_to_body.get(&meta.uuid) {
                if body_desc.kind == BodyKind::Kinematic
                    && let Some(rb) = self.bodies.get_mut(handle)
                {
                    let was_sleeping = rb.is_sleeping();
                    let is_fixed = rb.is_fixed();
                    let q = transform.rotation_quat();
                    let (axis, angle) = q.to_axis_angle();
                    let scaled = axis * angle;
                    rb.set_next_kinematic_translation(Vector::new(
                        transform.position[0],
                        transform.position[1],
                        transform.position[2],
                    ));
                    rb.set_next_kinematic_rotation(Rotation::from_scaled_axis(Vector::new(
                        scaled.x, scaled.y, scaled.z,
                    )));
                    if was_sleeping && !is_fixed && !rb.is_sleeping() {
                        self.sleeping_count = self.sleeping_count.saturating_sub(1);
                        self.active_body_count += 1;
                    }
                }
            } else {
                let q = transform.rotation_quat();
                let (axis, angle) = q.to_axis_angle();
                let scaled = axis * angle;
                let _ = self.register_body_with_rotation(
                    meta.uuid,
                    transform.position,
                    [scaled.x, scaled.y, scaled.z],
                    body_desc,
                    shape_desc,
                );
            }
        }

        let stale: Vec<EntityUuid> = self
            .entity_to_body
            .keys()
            .filter(|uuid| !seen.contains(uuid))
            .copied()
            .collect();
        for uuid in stale {
            self.remove_body(uuid);
        }
    }

    /// Writes simulated physics body poses back to `Transform3D` components in `AurexWorld`.
    pub fn sync_to_ecs(&self, world: &mut AurexWorld) {
        for (&uuid, &handle) in &self.entity_to_body {
            let Some(rb) = self.bodies.get(handle) else {
                continue;
            };
            if rb.is_fixed() {
                continue;
            }
            if rb.is_sleeping() {
                continue;
            }
            let Some(entity) = world.identities.get_entity(uuid) else {
                continue;
            };
            let Some(mut transform) = world.world.get_mut::<Transform3D>(entity) else {
                continue;
            };
            let pos = rb.translation();
            transform.position = [pos.x, pos.y, pos.z];
            let rot = rb.rotation();
            let q = Quat::from_xyzw(rot.x, rot.y, rot.z, rot.w);
            let (y, x, z) = q.to_euler(EulerRot::YXZ);
            transform.rotation_deg = [x.to_degrees(), y.to_degrees(), z.to_degrees()];
        }
    }

    /// Puts bodies beyond `sleep_radius_m` from `focus` to sleep, and wakes LOD-slept bodies
    /// that re-enter the radius.
    pub fn apply_physics_lod(&mut self, focus: [f32; 3], sleep_radius_m: f32) {
        let focus_vec = Vec3::from_array(focus);
        let radius_sq = sleep_radius_m.max(0.0).powi(2);

        let entries: Vec<(EntityUuid, RigidBodyHandle)> =
            self.entity_to_body.iter().map(|(&u, &h)| (u, h)).collect();

        for (uuid, handle) in entries {
            let Some(rb) = self.bodies.get_mut(handle) else {
                continue;
            };
            if rb.is_fixed() {
                continue;
            }

            let t = rb.translation();
            let pos = Vec3::new(t.x, t.y, t.z);
            let dist_sq = pos.distance_squared(focus_vec);

            if dist_sq > radius_sq {
                if !rb.is_sleeping() {
                    rb.sleep();
                    self.lod_sleeping.insert(uuid);
                    self.active_body_count = self.active_body_count.saturating_sub(1);
                    self.sleeping_count += 1;
                }
            } else if self.lod_sleeping.remove(&uuid) && rb.is_sleeping() {
                rb.wake_up(true);
                self.sleeping_count = self.sleeping_count.saturating_sub(1);
                self.active_body_count += 1;
            }
        }
    }

    /// Performs 4-wheel raycast suspension spring-damper simulation for a vehicle chassis.
    pub fn step_vehicle_suspension(
        &mut self,
        config: &VehicleRigConfig,
        dt: f32,
    ) -> EngineResult<[WheelContact; 4]> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(EngineError::validation("Vehicle step dt must be positive"));
        }
        let chassis_handle = *self
            .entity_to_body
            .get(&config.chassis_entity)
            .ok_or_else(|| {
                EngineError::not_found(format!(
                    "Vehicle chassis entity {} is not registered",
                    config.chassis_entity
                ))
            })?;

        let (chassis_pos, chassis_rot) = {
            let rb = self
                .bodies
                .get(chassis_handle)
                .ok_or_else(|| EngineError::not_found("Chassis rigid body missing"))?;
            let t = rb.translation();
            let r = rb.rotation();
            (
                Vec3::new(t.x, t.y, t.z),
                Quat::from_xyzw(r.x, r.y, r.z, r.w),
            )
        };

        let down_dir = (chassis_rot * Vec3::NEG_Y).normalize_or(Vec3::NEG_Y);
        let forward_dir = (chassis_rot * Vec3::NEG_Z).normalize_or(Vec3::NEG_Z);
        let ray_len = (config.rest_length + config.wheel_radius).max(0.05);
        let prev_compressions = self
            .vehicle_compressions
            .get(&config.chassis_entity)
            .copied()
            .unwrap_or([0.0; 4]);

        let mut contacts = [WheelContact::default(); 4];
        let mut next_compressions = [0.0_f32; 4];
        let mut impulses: Vec<(Vector, Vector)> = Vec::with_capacity(4);

        for (i, offset) in config.wheel_offsets.iter().enumerate() {
            let world_anchor = chassis_pos + chassis_rot * Vec3::from_array(*offset);
            let filter = QueryFilter::default()
                .exclude_rigid_body(chassis_handle)
                .exclude_sensors();

            if let Some(hit) = self.raycast_filtered(
                world_anchor.to_array(),
                down_dir.to_array(),
                ray_len,
                filter,
            ) {
                let spring_len = (hit.distance - config.wheel_radius).max(0.0);
                let compression = (config.rest_length - spring_len).clamp(0.0, config.rest_length);
                let compression_vel = (compression - prev_compressions[i]) / dt;
                let force = (config.stiffness * compression + config.damping * compression_vel)
                    .clamp(0.0, config.max_force.max(0.0));

                next_compressions[i] = compression;
                contacts[i] = WheelContact {
                    grounded: true,
                    compression,
                    suspension_force: force,
                    hit_point: hit.point,
                    hit_normal: hit.normal,
                };

                let up_normal = Vec3::from_array(hit.normal).normalize_or(Vec3::Y);
                let mut total_force = up_normal * force;
                if config.drive_force.abs() > 1e-4 {
                    let drive_dir = if i < 2 {
                        Quat::from_axis_angle(up_normal, config.steer_angle_rad) * forward_dir
                    } else {
                        forward_dir
                    };
                    total_force += drive_dir * (config.drive_force * 0.25);
                }

                let impulse = total_force * dt;
                impulses.push((
                    Vector::new(impulse.x, impulse.y, impulse.z),
                    Vector::new(world_anchor.x, world_anchor.y, world_anchor.z),
                ));
            }
        }

        if let Some(rb) = self.bodies.get_mut(chassis_handle) {
            let was_sleeping = rb.is_sleeping();
            let is_fixed = rb.is_fixed();
            for (impulse, point) in impulses {
                rb.apply_impulse_at_point(impulse, point, true);
            }
            if was_sleeping && !is_fixed && !rb.is_sleeping() {
                self.sleeping_count = self.sleeping_count.saturating_sub(1);
                self.active_body_count += 1;
            }
        }
        self.vehicle_compressions
            .insert(config.chassis_entity, next_compressions);
        Ok(contacts)
    }

    /// Spawns an articulated ragdoll chain of rigid bodies connected by spherical joints.
    pub fn spawn_ragdoll_chain(
        &mut self,
        root_pos: [f32; 3],
        limbs: &[RagdollLimbDesc],
    ) -> EngineResult<Vec<EntityUuid>> {
        if limbs.is_empty() {
            return Err(EngineError::validation(
                "Ragdoll chain requires at least one limb descriptor",
            ));
        }

        let mut spawned = Vec::with_capacity(limbs.len());
        let mut cursor = Vec3::from_array(root_pos);
        let mut prev_handle: Option<RigidBodyHandle> = None;

        for limb in limbs {
            let limb_offset = Vec3::from_array(limb.offset);
            cursor += limb_offset;

            let desc = PhysicsBodyDesc {
                kind: BodyKind::Dynamic,
                mass: limb.mass.max(0.1),
                linear_damping: 0.25,
                angular_damping: 0.35,
                ..PhysicsBodyDesc::default()
            };

            if let Err(err) =
                self.register_body(limb.entity, cursor.to_array(), desc, limb.collider)
            {
                for id in spawned {
                    self.remove_body(id);
                }
                return Err(err);
            }
            spawned.push(limb.entity);

            if let Some(curr_handle) = self.entity_to_body.get(&limb.entity).copied() {
                if let Some(parent_handle) = prev_handle {
                    let half = limb_offset * 0.5;
                    let mut builder = SphericalJointBuilder::new()
                        .contacts_enabled(false)
                        .local_anchor1(Vector::new(half.x, half.y, half.z))
                        .local_anchor2(Vector::new(-half.x, -half.y, -half.z));
                    if limb.swing_limit_rad > 0.0 && limb.swing_limit_rad.is_finite() {
                        let limit = limb.swing_limit_rad.clamp(0.01, std::f32::consts::PI);
                        builder = builder
                            .limits(JointAxis::AngX, [-limit, limit])
                            .limits(JointAxis::AngY, [-limit, limit])
                            .limits(JointAxis::AngZ, [-limit, limit]);
                    }
                    self.impulse_joints
                        .insert(parent_handle, curr_handle, builder.build(), true);
                }
                prev_handle = Some(curr_handle);
            }
        }

        Ok(spawned)
    }

    /// Synchronize active/sleeping counts from Rapier's `IslandManager` active body iterator.
    fn sync_counts_from_islands(&mut self) {
        let active = self
            .islands
            .active_bodies()
            .count()
            .min(self.non_fixed_body_count);
        self.active_body_count = active;
        self.sleeping_count = self.non_fixed_body_count.saturating_sub(active);
    }
}

fn validate_collider_shape(shape: &ColliderShapeDesc) -> EngineResult<()> {
    let valid = match *shape {
        ColliderShapeDesc::Box { half_extents } => {
            half_extents.iter().all(|v| v.is_finite() && *v > 0.0)
        }
        ColliderShapeDesc::Sphere { radius } => radius.is_finite() && radius > 0.0,
        ColliderShapeDesc::Capsule {
            half_height,
            radius,
        } => half_height.is_finite() && half_height >= 0.0 && radius.is_finite() && radius > 0.0,
        ColliderShapeDesc::Cylinder {
            half_height,
            radius,
        } => half_height.is_finite() && half_height > 0.0 && radius.is_finite() && radius > 0.0,
    };
    if !valid {
        return Err(EngineError::validation(
            "Collider dimensions must be finite and strictly positive",
        ));
    }
    Ok(())
}

fn build_collider(shape: ColliderShapeDesc, desc: &PhysicsBodyDesc) -> ColliderBuilder {
    let mut builder = match shape {
        ColliderShapeDesc::Box { half_extents } => {
            ColliderBuilder::cuboid(half_extents[0], half_extents[1], half_extents[2])
        }
        ColliderShapeDesc::Sphere { radius } => ColliderBuilder::ball(radius),
        ColliderShapeDesc::Capsule {
            half_height,
            radius,
        } => ColliderBuilder::capsule_y(half_height, radius),
        ColliderShapeDesc::Cylinder {
            half_height,
            radius,
        } => ColliderBuilder::cylinder(half_height, radius),
    };

    builder = builder
        .sensor(desc.is_trigger)
        .friction(desc.friction.max(0.0))
        .restitution(desc.restitution.clamp(0.0, 1.0))
        .collision_groups(InteractionGroups::new(
            Group::from_bits_truncate(desc.collision_layer.max(1)),
            Group::ALL,
            InteractionTestMode::And,
        ));

    if desc.is_trigger {
        builder = builder.active_events(ActiveEvents::COLLISION_EVENTS);
    }
    if desc.kind == BodyKind::Dynamic {
        builder = builder.mass(desc.mass.max(0.001));
    }
    builder
}

fn parse_body_desc(
    rb_comp: Option<&aurex_ecs::ComponentInstance>,
    col_comp: Option<&aurex_ecs::ComponentInstance>,
) -> PhysicsBodyDesc {
    let mut desc = PhysicsBodyDesc::default();

    if let Some(rb) = rb_comp {
        if let Some(PropertyValue::Enum { selected, .. }) = rb.fields.get("body_type") {
            desc.kind = match selected.as_str() {
                "static" | "fixed" => BodyKind::Static,
                "kinematic" => BodyKind::Kinematic,
                _ => BodyKind::Dynamic,
            };
        }
        if let Some(PropertyValue::Float(mass)) = rb.fields.get("mass") {
            desc.mass = (*mass as f32).max(0.001);
        }
        if let Some(PropertyValue::Float(gs)) = rb.fields.get("gravity_scale") {
            desc.gravity_scale = *gs as f32;
        }
        if let Some(PropertyValue::Bool(ccd)) = rb.fields.get("ccd") {
            desc.ccd = *ccd;
        }
    } else {
        desc.kind = BodyKind::Static;
    }

    if let Some(col) = col_comp {
        if let Some(PropertyValue::Bool(is_trigger)) = col.fields.get("is_trigger") {
            desc.is_trigger = *is_trigger;
        }
        if let Some(PropertyValue::Int(layer)) = col.fields.get("collision_layer") {
            desc.collision_layer = (*layer).clamp(1, u32::MAX as i64) as u32;
        }
    }

    desc
}

fn parse_collider_desc(
    col_comp: Option<&aurex_ecs::ComponentInstance>,
    scale: [f32; 3],
) -> ColliderShapeDesc {
    let sx = scale[0].abs().max(0.001);
    let sy = scale[1].abs().max(0.001);
    let sz = scale[2].abs().max(0.001);

    let mut half_extents = [0.5 * sx, 0.5 * sy, 0.5 * sz];
    let mut shape_name = "box";

    if let Some(col) = col_comp {
        if let Some(PropertyValue::Vec3(he)) = col.fields.get("half_extents") {
            half_extents = [
                he[0].abs().max(0.001) * sx,
                he[1].abs().max(0.001) * sy,
                he[2].abs().max(0.001) * sz,
            ];
        }
        if let Some(PropertyValue::Enum { selected, .. }) = col.fields.get("shape") {
            shape_name = selected.as_str();
        }
    }

    match shape_name {
        "sphere" => ColliderShapeDesc::Sphere {
            radius: half_extents[0].max(half_extents[1]).max(half_extents[2]),
        },
        "capsule" => ColliderShapeDesc::Capsule {
            half_height: half_extents[1],
            radius: half_extents[0].max(half_extents[2]),
        },
        "cylinder" => ColliderShapeDesc::Cylinder {
            half_height: half_extents[1],
            radius: half_extents[0].max(half_extents[2]),
        },
        _ => ColliderShapeDesc::Box { half_extents },
    }
}

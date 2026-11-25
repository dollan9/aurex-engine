#![forbid(unsafe_code)]

use aurex_core::EntityUuid;
use aurex_ecs::{AurexWorld, Hierarchy, Transform3D};
use glam::Mat4;
use std::collections::HashMap;

const MAX_HIERARCHY_DEPTH: usize = 128;

/// Telemetry for cached entity transform hierarchy and normal-matrix evaluation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TransformCacheStats {
    pub cached_entities: usize,
    pub cache_hits: u64,
    pub euler_recomputes: u64,
    pub world_matrix_recomputes: u64,
    pub normal_matrix_recomputes: u64,
}

/// Telemetry for instance-buffer uploads after frustum culling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InstanceUploadStats {
    pub last_instance_count: usize,
    pub last_uploaded_bytes: usize,
    pub total_uploads: u64,
    pub skipped_unchanged_uploads: u64,
}

#[derive(Debug, Clone)]
struct CachedTransformEntry {
    local_bits: [u32; 9],
    local_model: Mat4,
    parent: Option<EntityUuid>,
    world_model: Mat4,
    world_epoch: u64,
    parent_epoch_used: u64,
    normal_matrix: [[f32; 3]; 3],
    normal_epoch: u64,
    resolved_frame: u64,
    last_seen_frame: u64,
}

/// Persistent per-entity world-transform and normal-matrix cache avoiding redundant
/// per-frame Euler-to-quaternion trigonometry and hierarchy chain traversals.
#[derive(Debug, Default)]
pub(crate) struct WorldTransformCache {
    entries: HashMap<EntityUuid, CachedTransformEntry>,
    chain_scratch: Vec<EntityUuid>,
    current_frame: u64,
    next_epoch: u64,
    stats: TransformCacheStats,
}

impl WorldTransformCache {
    pub(crate) fn begin_frame(&mut self) {
        self.current_frame = self.current_frame.saturating_add(1);
    }

    pub(crate) fn end_frame(&mut self, world: &AurexWorld) {
        let frame = self.current_frame;
        self.entries.retain(|uuid, entry| {
            entry.last_seen_frame == frame || world.identities.get_entity(*uuid).is_some()
        });
        self.stats.cached_entities = self.entries.len();
    }

    pub(crate) fn stats(&self) -> TransformCacheStats {
        TransformCacheStats {
            cached_entities: self.entries.len(),
            ..self.stats
        }
    }

    /// Resolve the world-space `Mat4` for `uuid`, recomputing Euler local matrices and
    /// parent chains only when an entity or one of its ancestors changed.
    pub(crate) fn resolve_world_model(&mut self, world: &AurexWorld, uuid: EntityUuid) -> Mat4 {
        if let Some(entry) = self.entries.get_mut(&uuid)
            && entry.resolved_frame == self.current_frame
        {
            entry.last_seen_frame = self.current_frame;
            self.stats.cache_hits = self.stats.cache_hits.saturating_add(1);
            return entry.world_model;
        }

        self.chain_scratch.clear();
        let mut cursor = Some(uuid);
        let mut resolved_ancestor: Option<(Mat4, u64)> = None;

        while let Some(id) = cursor {
            if self.chain_scratch.len() >= MAX_HIERARCHY_DEPTH || self.chain_scratch.contains(&id) {
                break;
            }
            if let Some(cached) = self.entries.get_mut(&id)
                && cached.resolved_frame == self.current_frame
            {
                cached.last_seen_frame = self.current_frame;
                self.stats.cache_hits = self.stats.cache_hits.saturating_add(1);
                resolved_ancestor = Some((cached.world_model, cached.world_epoch));
                break;
            }
            let Some(entity) = world.identities.get_entity(id) else {
                break;
            };
            self.chain_scratch.push(id);
            cursor = world.world.get::<Hierarchy>(entity).and_then(|h| h.parent);
        }

        let (mut parent_world, mut parent_epoch) = resolved_ancestor.unwrap_or((Mat4::IDENTITY, 0));

        for idx in (0..self.chain_scratch.len()).rev() {
            let id = self.chain_scratch[idx];
            let Some(entity) = world.identities.get_entity(id) else {
                parent_world = Mat4::IDENTITY;
                parent_epoch = 0;
                continue;
            };

            let local = world
                .world
                .get::<Transform3D>(entity)
                .copied()
                .unwrap_or_default();
            let local_bits = transform_bits(&local);
            let parent = world.world.get::<Hierarchy>(entity).and_then(|h| h.parent);

            let (world_model, world_epoch) = self.upsert_resolved_node(
                id,
                &local,
                local_bits,
                parent,
                parent_world,
                parent_epoch,
            );
            parent_world = world_model;
            parent_epoch = world_epoch;
        }

        self.entries
            .get(&uuid)
            .map_or(Mat4::IDENTITY, |entry| entry.world_model)
    }

    /// Return the cached normal matrix for `uuid`, computing it at most once per world-matrix epoch.
    pub(crate) fn get_or_compute_normal_matrix<F>(
        &mut self,
        uuid: EntityUuid,
        compute: F,
    ) -> [[f32; 3]; 3]
    where
        F: FnOnce(Mat4) -> [[f32; 3]; 3],
    {
        let Some(entry) = self.entries.get_mut(&uuid) else {
            return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        };
        if entry.normal_epoch != entry.world_epoch {
            entry.normal_matrix = compute(entry.world_model);
            entry.normal_epoch = entry.world_epoch;
            self.stats.normal_matrix_recomputes =
                self.stats.normal_matrix_recomputes.saturating_add(1);
        }
        entry.normal_matrix
    }

    fn upsert_resolved_node(
        &mut self,
        id: EntityUuid,
        local: &Transform3D,
        local_bits: [u32; 9],
        parent: Option<EntityUuid>,
        parent_world: Mat4,
        parent_epoch: u64,
    ) -> (Mat4, u64) {
        if let Some(entry) = self.entries.get_mut(&id) {
            let local_dirty = entry.local_bits != local_bits;
            if local_dirty {
                entry.local_bits = local_bits;
                entry.local_model = local.model_matrix();
                self.stats.euler_recomputes = self.stats.euler_recomputes.saturating_add(1);
            }

            let parent_changed = entry.parent != parent;
            if parent_changed {
                entry.parent = parent;
            }

            let world_dirty =
                local_dirty || parent_changed || entry.parent_epoch_used != parent_epoch;
            if world_dirty {
                entry.world_model = parent_world * entry.local_model;
                self.next_epoch = self.next_epoch.saturating_add(1).max(1);
                entry.world_epoch = self.next_epoch;
                entry.parent_epoch_used = parent_epoch;
                self.stats.world_matrix_recomputes =
                    self.stats.world_matrix_recomputes.saturating_add(1);
            } else {
                self.stats.cache_hits = self.stats.cache_hits.saturating_add(1);
            }

            entry.resolved_frame = self.current_frame;
            entry.last_seen_frame = self.current_frame;
            (entry.world_model, entry.world_epoch)
        } else {
            let local_model = local.model_matrix();
            let world_model = parent_world * local_model;
            self.next_epoch = self.next_epoch.saturating_add(1).max(1);
            let world_epoch = self.next_epoch;
            self.stats.euler_recomputes = self.stats.euler_recomputes.saturating_add(1);
            self.stats.world_matrix_recomputes =
                self.stats.world_matrix_recomputes.saturating_add(1);

            self.entries.insert(
                id,
                CachedTransformEntry {
                    local_bits,
                    local_model,
                    parent,
                    world_model,
                    world_epoch,
                    parent_epoch_used: parent_epoch,
                    normal_matrix: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                    normal_epoch: 0,
                    resolved_frame: self.current_frame,
                    last_seen_frame: self.current_frame,
                },
            );
            (world_model, world_epoch)
        }
    }
}

fn canonical_bits(v: f32) -> u32 {
    if v == 0.0 {
        0.0_f32.to_bits()
    } else if v.is_nan() {
        f32::NAN.to_bits()
    } else {
        v.to_bits()
    }
}

fn transform_bits(t: &Transform3D) -> [u32; 9] {
    [
        canonical_bits(t.position[0]),
        canonical_bits(t.position[1]),
        canonical_bits(t.position[2]),
        canonical_bits(t.rotation_deg[0]),
        canonical_bits(t.rotation_deg[1]),
        canonical_bits(t.rotation_deg[2]),
        canonical_bits(t.scale[0]),
        canonical_bits(t.scale[1]),
        canonical_bits(t.scale[2]),
    ]
}

#[cfg(test)]
mod tests {
    use super::WorldTransformCache;
    use aurex_core::EngineResult;
    use aurex_ecs::{AurexWorld, Transform3D};
    use glam::Vec3;

    #[test]
    fn world_transform_cache_avoids_redundant_euler_and_propagates_parent_changes()
    -> EngineResult<()> {
        let mut world = AurexWorld::new();
        // Spawn leaf before parent to verify order-independent hierarchy resolution.
        let leaf = world.spawn_named(
            "Leaf",
            Transform3D {
                position: [2.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            },
        );
        let mid = world.spawn_named(
            "Mid",
            Transform3D {
                position: [0.0, 3.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            },
        );
        let root = world.spawn_named(
            "Root",
            Transform3D {
                position: [1.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            },
        );
        let sibling = world.spawn_named(
            "Sibling",
            Transform3D {
                position: [5.0, 0.0, 0.0],
                rotation_deg: [15.0, 30.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            },
        );

        world.set_parent(mid, Some(root))?;
        world.set_parent(leaf, Some(mid))?;

        let mut cache = WorldTransformCache::default();

        // Frame 1: cold cache computes all 4 Euler local transforms and world matrices once.
        cache.begin_frame();
        let m_leaf_1 = cache.resolve_world_model(&world, leaf);
        let _ = cache.resolve_world_model(&world, mid);
        let _ = cache.resolve_world_model(&world, root);
        let _ = cache.resolve_world_model(&world, sibling);
        cache.end_frame(&world);

        assert!((m_leaf_1.transform_point3(Vec3::ZERO) - Vec3::new(3.0, 3.0, 0.0)).length() < 1e-5);
        let s1 = cache.stats();
        assert_eq!(s1.cached_entities, 4);
        assert_eq!(s1.euler_recomputes, 4);
        assert_eq!(s1.world_matrix_recomputes, 4);

        // Frame 2: zero changes -> zero Euler or world-matrix recomputes.
        cache.begin_frame();
        let m_leaf_2 = cache.resolve_world_model(&world, leaf);
        let _ = cache.resolve_world_model(&world, mid);
        let _ = cache.resolve_world_model(&world, root);
        let _ = cache.resolve_world_model(&world, sibling);
        cache.end_frame(&world);

        assert_eq!(m_leaf_1, m_leaf_2);
        let s2 = cache.stats();
        assert_eq!(s2.euler_recomputes, s1.euler_recomputes);
        assert_eq!(s2.world_matrix_recomputes, s1.world_matrix_recomputes);
        assert!(s2.cache_hits > s1.cache_hits);

        // Frame 3: rotate only root by +90 deg around Y -> only root runs Euler math;
        // mid and leaf propagate world matrices; sibling stays cached.
        if let Some(root_ent) = world.identities.get_entity(root)
            && let Some(mut tr) = world.world.get_mut::<Transform3D>(root_ent)
        {
            tr.rotation_deg = [0.0, 90.0, 0.0];
        }
        cache.begin_frame();
        let m_leaf_3 = cache.resolve_world_model(&world, leaf);
        let _ = cache.resolve_world_model(&world, mid);
        let _ = cache.resolve_world_model(&world, root);
        let _ = cache.resolve_world_model(&world, sibling);
        cache.end_frame(&world);

        let p3 = m_leaf_3.transform_point3(Vec3::ZERO);
        assert!(
            (p3 - Vec3::new(1.0, 3.0, -2.0)).length() < 1e-4,
            "got {p3:?}"
        );
        let s3 = cache.stats();
        assert_eq!(s3.euler_recomputes, s2.euler_recomputes + 1);
        assert_eq!(s3.world_matrix_recomputes, s2.world_matrix_recomputes + 3);

        // Frame 4: detach leaf -> world matrix updates without Euler recompute; despawn sibling -> pruned.
        world.set_parent(leaf, None)?;
        assert!(world.despawn(sibling));
        cache.begin_frame();
        let m_leaf_4 = cache.resolve_world_model(&world, leaf);
        let _ = cache.resolve_world_model(&world, mid);
        let _ = cache.resolve_world_model(&world, root);
        cache.end_frame(&world);

        let p4 = m_leaf_4.transform_point3(Vec3::ZERO);
        assert!((p4 - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-5);
        let s4 = cache.stats();
        assert_eq!(s4.cached_entities, 3);
        assert_eq!(s4.euler_recomputes, s3.euler_recomputes);
        assert_eq!(s4.world_matrix_recomputes, s3.world_matrix_recomputes + 1);

        Ok(())
    }
}

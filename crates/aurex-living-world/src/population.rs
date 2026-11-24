#![forbid(unsafe_code)]

use crate::npc::{NpcRecord, NpcTemplate, randomize_npc};
use aurex_core::{
    AuthorityState, ChunkCoord, DeterministicRng, EntityUuid, FactionId, SimulationLod, SpeciesId,
};
use serde::{Deserialize, Serialize};

/// 100% data-driven species rule definition. All traits (sleeper capability, infection
/// transmission, death transformation, nocturnal scaling, pack behavior, tool usage,
/// migration, and group pooling) are configurable data rather than hardcoded logic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeciesDefinition {
    pub id: SpeciesId,
    pub display_name: String,
    pub sleeper_capable: bool,
    pub infectious_bite: bool,
    pub transforms_on_death_to: Option<SpeciesId>,
    pub nocturnal_boost: f32,
    pub pack_behavior: bool,
    pub can_use_tools: bool,
    pub migratory: bool,
    pub group_poolable: bool,
    pub base_health: f32,
    pub base_speed_mps: f32,
    pub base_vision_m: f32,
    pub base_hearing_m: f32,
    pub default_brain_graph_id: String,
    pub default_template: NpcTemplate,
}

impl SpeciesDefinition {
    #[must_use]
    pub fn new(id: SpeciesId, display_name: impl Into<String>) -> Self {
        let template = NpcTemplate {
            species: id.clone(),
            ..NpcTemplate::default()
        };
        Self {
            id,
            display_name: display_name.into(),
            sleeper_capable: false,
            infectious_bite: false,
            transforms_on_death_to: None,
            nocturnal_boost: 1.0,
            pack_behavior: false,
            can_use_tools: true,
            migratory: false,
            group_poolable: false,
            base_health: 100.0,
            base_speed_mps: 3.8,
            base_vision_m: 35.0,
            base_hearing_m: 28.0,
            default_brain_graph_id: "default_autonomous".to_string(),
            default_template: template,
        }
    }
}

/// Pooled `SimLod3GroupPool` population aggregate for any distant group-poolable species.
/// Splits cleanly into individual `NpcRecord`s when entering `SimLod0..2` and merges back
/// when distant while conserving exact living population totals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PopulationGroup {
    pub id: EntityUuid,
    pub species: SpeciesId,
    pub count: u32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub migration_target: Option<[f32; 3]>,
    pub faction: Option<FactionId>,
    pub home_chunk: ChunkCoord,
    pub is_split: bool,
    /// Preserved individual records when previously spawned agents are demoted back to a pool.
    #[serde(default)]
    pub preserved_members: Vec<NpcRecord>,
    /// Monotonic counter so repeated split/merge cycles derive unique deterministic IDs.
    #[serde(default)]
    pub next_spawn_index: u64,
}

impl PopulationGroup {
    #[must_use]
    pub fn new(
        id: EntityUuid,
        species: SpeciesId,
        count: u32,
        position: [f32; 3],
        migration_target: Option<[f32; 3]>,
    ) -> Self {
        Self {
            id,
            species,
            count,
            position,
            velocity: [0.0, 0.0, 0.0],
            migration_target,
            faction: None,
            home_chunk: ChunkCoord::from_world_pos(
                position[0],
                position[2],
                ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
            ),
            is_split: false,
            preserved_members: Vec::new(),
            next_spawn_index: 1,
        }
    }

    /// Advances group-level migration toward `migration_target` or along `velocity`.
    pub fn step_migration(&mut self, dt_seconds: f32, speed_mps: f32) {
        if self.count == 0 || !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return;
        }
        if let Some(target) = self.migration_target {
            let dx = target[0] - self.position[0];
            let dy = target[1] - self.position[1];
            let dz = target[2] - self.position[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            let step_dist = speed_mps.max(0.0) * dt_seconds;
            if dist_sq <= step_dist * step_dist {
                self.position = target;
                self.velocity = [0.0, 0.0, 0.0];
                self.migration_target = None;
            } else if dist_sq > 0.0001 {
                let inv_dist = dist_sq.sqrt().recip();
                let dir = [dx * inv_dist, dy * inv_dist, dz * inv_dist];
                self.velocity = [dir[0] * speed_mps, dir[1] * speed_mps, dir[2] * speed_mps];
                self.position[0] += dir[0] * step_dist;
                self.position[1] += dir[1] * step_dist;
                self.position[2] += dir[2] * step_dist;
            }
        } else {
            self.position[0] += self.velocity[0] * dt_seconds;
            self.position[1] += self.velocity[1] * dt_seconds;
            self.position[2] += self.velocity[2] * dt_seconds;
        }
        self.home_chunk = ChunkCoord::from_world_pos(
            self.position[0],
            self.position[2],
            ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
        );
    }

    /// Splits this pooled group into individual `NpcRecord`s when entering `SimLod0..2`.
    /// Sets `self.count = 0` and `self.is_split = true` so total living population is conserved.
    pub fn split_into_individuals(
        &mut self,
        species_def: &SpeciesDefinition,
        rng: &mut DeterministicRng,
    ) -> Vec<NpcRecord> {
        let total = self.count;
        if total == 0 {
            self.is_split = true;
            return Vec::new();
        }

        let mut individuals = Vec::with_capacity(total as usize);
        let group_seed = self.id.0.as_u128() as u64;

        // Reuse preserved records first to maintain continuity across split/merge cycles.
        while individuals.len() < total as usize {
            let Some(mut npc) = self.preserved_members.pop() else {
                break;
            };
            if !npc.alive {
                continue;
            }
            let offset_x = rng.range_f32(-6.0, 6.0);
            let offset_z = rng.range_f32(-6.0, 6.0);
            npc.position = [
                self.position[0] + offset_x,
                self.position[1],
                self.position[2] + offset_z,
            ];
            npc.nav_region = ChunkCoord::from_world_pos(
                npc.position[0],
                npc.position[2],
                ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
            );
            npc.group_id = Some(self.id);
            npc.authority.state = AuthorityState::BackgroundDataSim;
            npc.authority.lod = SimulationLod::Lod2AbstractData;
            individuals.push(npc);
        }

        let mut template = species_def.default_template.clone();
        template.species = species_def.id.clone();
        template.base_health = species_def.base_health;
        template.base_speed_mps = species_def.base_speed_mps;
        template.vision_m = species_def.base_vision_m;
        template.hearing_m = species_def.base_hearing_m;
        template.brain_graph_id = species_def.default_brain_graph_id.clone();

        while individuals.len() < total as usize {
            let spawn_idx = self.next_spawn_index;
            self.next_spawn_index = self.next_spawn_index.saturating_add(1);
            let member_id = EntityUuid::from_seed_and_index(group_seed ^ 0xA5A5_5A5A, spawn_idx);
            let offset_x = rng.range_f32(-8.0, 8.0);
            let offset_z = rng.range_f32(-8.0, 8.0);
            let pos = [
                self.position[0] + offset_x,
                self.position[1],
                self.position[2] + offset_z,
            ];
            let mut npc = randomize_npc(rng, member_id, pos, &template, self.faction, None);
            npc.group_id = Some(self.id);
            npc.authority.state = AuthorityState::BackgroundDataSim;
            npc.authority.lod = SimulationLod::Lod2AbstractData;
            individuals.push(npc);
        }

        self.count = 0;
        self.is_split = true;
        individuals
    }

    /// Merges individual `NpcRecord`s back into this `PopulationGroup` when demoted to `SimLod3`.
    /// Only living individuals are counted, preserving exact population conservation.
    pub fn merge_from_individuals(&mut self, individuals: Vec<NpcRecord>) -> u32 {
        let mut sum_pos = [0.0_f64; 3];
        let mut merged_count = 0_u32;

        for mut npc in individuals {
            if !npc.alive {
                continue;
            }
            if self
                .preserved_members
                .iter()
                .any(|existing| existing.id == npc.id)
            {
                continue;
            }
            sum_pos[0] += f64::from(npc.position[0]);
            sum_pos[1] += f64::from(npc.position[1]);
            sum_pos[2] += f64::from(npc.position[2]);
            npc.authority
                .demote_to_background(SimulationLod::Lod3GroupPool);
            self.preserved_members.push(npc);
            merged_count = merged_count.saturating_add(1);
        }

        if merged_count > 0 {
            let existing_weight = f64::from(self.count);
            let added_weight = f64::from(merged_count);
            let total_weight = existing_weight + added_weight;
            self.position = [
                ((f64::from(self.position[0]) * existing_weight + sum_pos[0]) / total_weight)
                    as f32,
                ((f64::from(self.position[1]) * existing_weight + sum_pos[1]) / total_weight)
                    as f32,
                ((f64::from(self.position[2]) * existing_weight + sum_pos[2]) / total_weight)
                    as f32,
            ];
            self.home_chunk = ChunkCoord::from_world_pos(
                self.position[0],
                self.position[2],
                ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
            );
            self.count = self.count.saturating_add(merged_count);
        }
        self.is_split = false;
        merged_count
    }
}

#![forbid(unsafe_code)]

use crate::brain::{BrainContext, BrainEvaluator, BrainGraph, CustomBrainRegistry};
use crate::factions::{
    ActiveRaidState, FactionRecord, OffscreenRaidEngine, SettlementRecord, TradeCaravan,
};
use crate::npc::{NpcRecord, TrustDeedKind, make_npc_from_entity};
use crate::perception::{
    EmergentWorldRules, EnvironmentFactors, PerceivedTarget, PerceptionEngine, SoundEmission,
    TrailSignal,
};
use crate::population::{PopulationGroup, SpeciesDefinition};
use crate::spatial::SpatialHashGrid;
use aurex_core::{
    AuthorityState, ChunkCoord, DeterministicRng, EngineError, EngineResult, EntityUuid, FactionId,
    LodHysteresisConfig, SimulationClock, SimulationLod, SpeciesId, StructuralPartId,
};
use aurex_ecs::{AurexWorld, PropertyValue, Transform3D};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;

/// Structured event recorded in `LivingWorldSimulation::event_history`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorldSimEvent {
    BaseDiscovered {
        sim_tick: u64,
        discoverer: EntityUuid,
        base_id: EntityUuid,
    },
    RumorShared {
        sim_tick: u64,
        speaker: EntityUuid,
        listener: EntityUuid,
        rumors_count: usize,
    },
    BetrayalTriggered {
        sim_tick: u64,
        npc_id: EntityUuid,
        former_faction: FactionId,
        risk: f32,
    },
    RaidRoundResolved {
        sim_tick: u64,
        raid_id: EntityUuid,
        round: u32,
        permanent_deaths: u32,
        ammo_expended: u32,
        damaged_parts: Vec<(StructuralPartId, f32)>,
    },
    RaidPromotedTo3D {
        sim_tick: u64,
        raid_id: EntityUuid,
        promoted_entities: Vec<EntityUuid>,
    },
    BuildingCleared {
        sim_tick: u64,
        settlement_id: EntityUuid,
        building_id: EntityUuid,
    },
    PopulationGroupSplit {
        sim_tick: u64,
        group_id: EntityUuid,
        spawned_count: usize,
    },
    PopulationGroupMerged {
        sim_tick: u64,
        group_id: EntityUuid,
        merged_count: u32,
    },
    NpcDied {
        sim_tick: u64,
        npc_id: EntityUuid,
        transformed_to: Option<SpeciesId>,
    },
    CompanionRecruited {
        sim_tick: u64,
        npc_id: EntityUuid,
        leader_id: EntityUuid,
    },
    OffspringBorn {
        sim_tick: u64,
        child_id: EntityUuid,
        parents: Vec<EntityUuid>,
    },
    FactionLeaderSucceeded {
        sim_tick: u64,
        faction_id: FactionId,
        new_leader: Option<EntityUuid>,
        splintered: bool,
    },
    CaravanWipedOut {
        sim_tick: u64,
        caravan_id: EntityUuid,
        faction_id: FactionId,
    },
    DormantOccupantsAwakened {
        sim_tick: u64,
        settlement_id: EntityUuid,
        building_id: EntityUuid,
        awakened_ids: Vec<EntityUuid>,
    },
}

#[derive(Serialize)]
struct DeterministicHashView<'a> {
    clock: &'a SimulationClock,
    rng: &'a DeterministicRng,
    rules: &'a EmergentWorldRules,
    lod_config: &'a LodHysteresisConfig,
    npcs: &'a BTreeMap<EntityUuid, NpcRecord>,
    factions: &'a BTreeMap<FactionId, FactionRecord>,
    settlements: &'a BTreeMap<EntityUuid, SettlementRecord>,
    species_defs: &'a BTreeMap<SpeciesId, SpeciesDefinition>,
    population_groups: &'a BTreeMap<EntityUuid, PopulationGroup>,
    active_raids: &'a BTreeMap<EntityUuid, ActiveRaidState>,
    caravans: &'a BTreeMap<EntityUuid, TradeCaravan>,
    event_history: &'a [WorldSimEvent],
}

/// Authoritative data-first Living World simulation orchestrating NPCs, perception,
/// memory, offline GOAP/Utility/BT brains, factions, offscreen raids, and pooled groups.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LivingWorldSimulation {
    pub clock: SimulationClock,
    pub rng: DeterministicRng,
    pub rules: EmergentWorldRules,
    pub lod_config: LodHysteresisConfig,
    #[serde(skip)]
    pub spatial: SpatialHashGrid,
    pub npcs: BTreeMap<EntityUuid, NpcRecord>,
    pub factions: BTreeMap<FactionId, FactionRecord>,
    pub settlements: BTreeMap<EntityUuid, SettlementRecord>,
    pub species_defs: BTreeMap<SpeciesId, SpeciesDefinition>,
    pub population_groups: BTreeMap<EntityUuid, PopulationGroup>,
    pub active_raids: BTreeMap<EntityUuid, ActiveRaidState>,
    #[serde(default)]
    pub caravans: BTreeMap<EntityUuid, TradeCaravan>,
    pub brain_graphs: BTreeMap<String, BrainGraph>,
    pub perception_engine: PerceptionEngine,
    pub raid_engine: OffscreenRaidEngine,
    pub environment: EnvironmentFactors,
    pub pending_sounds: Vec<SoundEmission>,
    pub active_trails: Vec<TrailSignal>,
    pub event_history: Vec<WorldSimEvent>,
    #[serde(default = "default_enable_lod_cadence")]
    pub enable_lod_cadence: bool,
    #[serde(skip)]
    pub custom_brain_registry: CustomBrainRegistry,
}

fn default_enable_lod_cadence() -> bool {
    true
}

impl LivingWorldSimulation {
    #[must_use]
    pub fn new(seed: u64, rules: EmergentWorldRules) -> Self {
        let mut brain_graphs = BTreeMap::new();
        brain_graphs.insert(
            "default_autonomous".to_string(),
            BrainGraph::default_autonomous("default_autonomous"),
        );

        let mut species_defs = BTreeMap::new();
        let mut default_human = SpeciesDefinition::new(SpeciesId::new("human"), "Human");
        default_human.can_use_tools = true;
        species_defs.insert(default_human.id.clone(), default_human);

        Self {
            clock: SimulationClock::default(),
            rng: DeterministicRng::from_seed(seed),
            rules,
            lod_config: LodHysteresisConfig::default(),
            spatial: SpatialHashGrid::new(16.0),
            npcs: BTreeMap::new(),
            factions: BTreeMap::new(),
            settlements: BTreeMap::new(),
            species_defs,
            population_groups: BTreeMap::new(),
            active_raids: BTreeMap::new(),
            caravans: BTreeMap::new(),
            brain_graphs,
            perception_engine: PerceptionEngine::default(),
            raid_engine: OffscreenRaidEngine,
            environment: EnvironmentFactors::default(),
            pending_sounds: Vec::new(),
            active_trails: Vec::new(),
            event_history: Vec::new(),
            enable_lod_cadence: true,
            custom_brain_registry: CustomBrainRegistry::new(),
        }
    }

    pub fn register_species(&mut self, def: SpeciesDefinition) {
        self.species_defs.insert(def.id.clone(), def);
    }

    pub fn register_brain_graph(&mut self, graph: BrainGraph) {
        self.brain_graphs.insert(graph.id.clone(), graph);
    }

    pub fn add_npc(&mut self, npc: NpcRecord) {
        if npc.alive {
            self.spatial.upsert(npc.id, npc.position);
        }
        if let Some(faction_id) = npc.faction
            && let Some(faction) = self.factions.get_mut(&faction_id)
        {
            faction.add_member(npc.id);
        }
        self.npcs.insert(npc.id, npc);
    }

    pub fn add_faction(&mut self, faction: FactionRecord) {
        self.factions.insert(faction.id, faction);
    }

    pub fn add_settlement(&mut self, settlement: SettlementRecord) {
        self.settlements.insert(settlement.id, settlement);
    }

    pub fn add_population_group(&mut self, group: PopulationGroup) {
        self.population_groups.insert(group.id, group);
    }

    pub fn start_raid(&mut self, raid: ActiveRaidState) {
        self.active_raids.insert(raid.raid_id, raid);
    }

    pub fn emit_sound(&mut self, sound: SoundEmission) {
        self.pending_sounds.push(sound);
    }

    pub fn rebuild_spatial_index(&mut self) {
        self.spatial.clear();
        for npc in self.npcs.values() {
            if npc.alive {
                self.spatial.upsert(npc.id, npc.position);
            }
        }
    }

    /// Advances the Living World by `dt_seconds` (one simulation step).
    pub fn step(&mut self, dt_seconds: f64) {
        if self.clock.paused || !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return;
        }
        let scaled_dt = dt_seconds * self.clock.time_scale.max(0.0);
        self.clock.tick = self.clock.tick.saturating_add(1);
        self.clock.elapsed_sim_seconds += scaled_dt;

        let sim_tick = self.clock.tick;
        let dt_f32 = scaled_dt as f32;
        let dt_hours = (scaled_dt / 3600.0) as f32;
        let hour = self.clock.hour_of_day();
        let is_night = !(6.0..20.0).contains(&hour);

        // 1. Update individual needs, memories, movement, and spatial grid only if moved.
        let mut npc_ids: Vec<EntityUuid> = Vec::with_capacity(self.npcs.len());
        let mut moved_updates: Vec<(EntityUuid, [f32; 3])> = Vec::new();
        for (&id, npc) in &mut self.npcs {
            npc_ids.push(id);
            if !npc.alive {
                continue;
            }
            npc.needs.apply_decay(dt_hours);
            npc.memory.decay(dt_hours);

            if let Some(dest) = npc.destination {
                let dx = dest[0] - npc.position[0];
                let dy = dest[1] - npc.position[1];
                let dz = dest[2] - npc.position[2];
                let dist_sq = dx * dx + dy * dy + dz * dz;
                let step_dist = npc.speed_mps.max(0.1) * dt_f32;
                if dist_sq <= step_dist * step_dist {
                    npc.position = dest;
                    npc.destination = None;
                } else if dist_sq > 0.0001 {
                    let inv_len = dist_sq.sqrt().recip();
                    let dir = [dx * inv_len, dy * inv_len, dz * inv_len];
                    npc.position[0] += dir[0] * step_dist;
                    npc.position[1] += dir[1] * step_dist;
                    npc.position[2] += dir[2] * step_dist;
                    npc.facing_yaw_rad = dir[2].atan2(dir[0]);
                }
                npc.nav_region = ChunkCoord::from_world_pos(
                    npc.position[0],
                    npc.position[2],
                    ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
                );
                if self.rules.enable_scent_and_tracks && step_dist >= 0.5 {
                    self.active_trails.push(TrailSignal {
                        source_id: id,
                        position: npc.position,
                        strength: 0.75,
                        age_seconds: 0.0,
                        tag: format!("tracks:{}", npc.species),
                    });
                }
                moved_updates.push((id, npc.position));
            }
        }
        for (id, pos) in moved_updates {
            self.spatial.upsert(id, pos);
        }

        // 2. Collect settlement building targets (concealed sites) without exposing them globally.
        let mut concealed_buildings: Vec<PerceivedTarget> = Vec::new();
        for settlement in self.settlements.values() {
            for building in &settlement.buildings {
                if building.is_concealed {
                    concealed_buildings.push(PerceivedTarget {
                        id: building.building_id,
                        position: building.position,
                        is_concealed_base: true,
                        stealth_factor: building.stealth_factor,
                        noise_db: 0.0,
                        occluded_by_terrain_or_walls: building.stealth_factor >= 0.95,
                        faction: settlement.owner_faction,
                    });
                }
            }
        }

        // 3. Spatial-grid-accelerated parallel perception & offline BrainEvaluator with LOD cadence.
        let evaluator = BrainEvaluator;
        let default_graph = BrainGraph::default_autonomous("default_autonomous");
        let step_base_seed = self.rng.next_u64();
        let force_every_tick = !self.enable_lod_cadence
            || !self.pending_sounds.is_empty()
            || !concealed_buildings.is_empty()
            || !self.active_raids.is_empty();

        let think_ids: Vec<EntityUuid> = npc_ids
            .iter()
            .copied()
            .filter(|id| {
                let Some(npc) = self.npcs.get(id) else {
                    return false;
                };
                if !npc.alive || npc.authority.lod == SimulationLod::Lod3GroupPool {
                    return false;
                }
                if force_every_tick
                    || npc.authority.lod == SimulationLod::Lod0Full3D
                    || npc.last_decision.is_none()
                {
                    return true;
                }
                let bucket = (id.0.as_u128() as u64) & 15;
                match npc.authority.lod {
                    SimulationLod::Lod0Full3D => true,
                    SimulationLod::Lod1Reduced => sim_tick.wrapping_add(bucket).is_multiple_of(4),
                    SimulationLod::Lod2AbstractData => {
                        sim_tick.wrapping_add(bucket).is_multiple_of(16)
                    }
                    SimulationLod::Lod3GroupPool => false,
                }
            })
            .collect();

        let eval_ctx = NpcStepEvalCtx {
            sim_tick,
            dt_hours,
            is_night,
            step_base_seed,
            npcs: &self.npcs,
            spatial: &self.spatial,
            factions: &self.factions,
            species_defs: &self.species_defs,
            brain_graphs: &self.brain_graphs,
            default_graph: &default_graph,
            evaluator: &evaluator,
            perception_engine: &self.perception_engine,
            pending_sounds: &self.pending_sounds,
            active_trails: &self.active_trails,
            concealed_buildings: &concealed_buildings,
            environment: &self.environment,
            rules: &self.rules,
            custom_brain_registry: &self.custom_brain_registry,
        };

        let eval_results: Vec<NpcStepDelta> = if think_ids.len() >= 64 {
            think_ids
                .par_iter()
                .map_init(
                    || Vec::<(EntityUuid, f32)>::with_capacity(16),
                    |neighbors_buf, &id| evaluate_npc_parallel(id, &eval_ctx, neighbors_buf),
                )
                .collect()
        } else {
            let mut neighbors_buf = Vec::<(EntityUuid, f32)>::with_capacity(16);
            think_ids
                .iter()
                .map(|&id| evaluate_npc_parallel(id, &eval_ctx, &mut neighbors_buf))
                .collect()
        };

        for res in eval_results {
            for base_id in res.newly_discovered_bases {
                self.event_history.push(WorldSimEvent::BaseDiscovered {
                    sim_tick,
                    discoverer: res.id,
                    base_id,
                });
            }
            if let Some(betrayed_faction) = res.betrayed_faction {
                if let Some(f) = self.factions.get_mut(&betrayed_faction) {
                    f.remove_member(res.id);
                }
                self.event_history.push(WorldSimEvent::BetrayalTriggered {
                    sim_tick,
                    npc_id: res.id,
                    former_faction: betrayed_faction,
                    risk: res.betrayal_risk,
                });
            }
            let can_share_rumors =
                self.rules.allow_rumor_sharing && res.updated_npc.current_activity == "communicate";
            let partner_candidate = res.rumor_partner;
            let mut speaker_snapshot = if can_share_rumors && partner_candidate.is_some() {
                Some(res.updated_npc.clone())
            } else {
                None
            };
            self.npcs.insert(res.id, res.updated_npc);

            if let (Some(speaker), Some(partner_id)) = (speaker_snapshot.take(), partner_candidate)
                && let Some(partner) = self.npcs.get_mut(&partner_id)
            {
                let shared_rumors = speaker.memory.share_rumor_with(
                    &mut partner.memory,
                    speaker.personality.trust,
                    2,
                );
                let shared_knowledge = speaker
                    .knowledge
                    .share_knowledge_with(&mut partner.knowledge, sim_tick);
                if shared_rumors > 0 || shared_knowledge > 0 {
                    self.event_history.push(WorldSimEvent::RumorShared {
                        sim_tick,
                        speaker: res.id,
                        listener: partner_id,
                        rumors_count: shared_rumors + shared_knowledge,
                    });
                }
            }
        }

        // 4. Advance pooled migrating population groups and natural migration into buildings.
        let group_ids: Vec<EntityUuid> = self.population_groups.keys().copied().collect();
        for group_id in group_ids {
            let Some(group) = self.population_groups.get_mut(&group_id) else {
                continue;
            };
            if group.is_split || group.count == 0 {
                continue;
            }
            let species_def = self.species_defs.get(&group.species);
            let migratory = species_def.is_some_and(|s| s.migratory);
            let speed = species_def.map_or(2.0, |s| s.base_speed_mps);
            if migratory {
                group.step_migration(dt_f32, speed);
            }
        }

        // 5. Step active offscreen raids.
        let raid_ids: Vec<EntityUuid> = self.active_raids.keys().copied().collect();
        for raid_id in raid_ids {
            let Some(mut raid) = self.active_raids.remove(&raid_id) else {
                continue;
            };
            if raid.active && !raid.promoted_to_3d {
                let outcome = self.raid_engine.step_raid_round(
                    &mut raid,
                    &mut self.npcs,
                    &mut self.factions,
                    &mut self.settlements,
                    &mut self.rng,
                );
                if outcome.round > 0 {
                    self.event_history.push(WorldSimEvent::RaidRoundResolved {
                        sim_tick,
                        raid_id,
                        round: outcome.round,
                        permanent_deaths: outcome.permanent_deaths,
                        ammo_expended: outcome.ammo_expended,
                        damaged_parts: outcome.structural_damage,
                    });
                }
                self.handle_post_combat_deaths(&raid, sim_tick);
            }
            self.active_raids.insert(raid_id, raid);
        }

        // 6. Optional auto-respawn ONLY when explicitly enabled in EmergentWorldRules.
        if self.rules.auto_respawn_cleared_buildings {
            let default_species = SpeciesId::new("human");
            for settlement in self.settlements.values_mut() {
                for building in &mut settlement.buildings {
                    if building.cleared && building.dormant_occupants_remaining == 0 {
                        building.migrate_occupants_in(&default_species, 1);
                    }
                }
            }
        }

        // 6b. Step active trade caravans; wipe permanently if all traders die.
        let caravan_ids: Vec<EntityUuid> = self.caravans.keys().copied().collect();
        for caravan_id in caravan_ids {
            let Some(mut caravan) = self.caravans.remove(&caravan_id) else {
                continue;
            };
            if caravan.alive {
                let any_trader_alive = caravan
                    .trader_ids
                    .iter()
                    .any(|tid| self.npcs.get(tid).is_some_and(|n| n.alive));
                if !any_trader_alive {
                    caravan.alive = false;
                    self.event_history.push(WorldSimEvent::CaravanWipedOut {
                        sim_tick,
                        caravan_id,
                        faction_id: caravan.faction_id,
                    });
                } else {
                    let origin = self
                        .settlements
                        .get(&caravan.origin_settlement)
                        .map_or(caravan.position, |s| s.center);
                    let dest = self
                        .settlements
                        .get(&caravan.destination_settlement)
                        .map_or(caravan.position, |s| s.center);
                    caravan.progress = (caravan.progress + dt_f32 * 0.005).min(1.0);
                    caravan.position = [
                        origin[0] + (dest[0] - origin[0]) * caravan.progress,
                        origin[1] + (dest[1] - origin[1]) * caravan.progress,
                        origin[2] + (dest[2] - origin[2]) * caravan.progress,
                    ];
                    if caravan.progress >= 1.0 {
                        std::mem::swap(
                            &mut caravan.origin_settlement,
                            &mut caravan.destination_settlement,
                        );
                        caravan.progress = 0.0;
                    }
                    for &tid in &caravan.trader_ids {
                        if let Some(npc) = self.npcs.get_mut(&tid)
                            && npc.alive
                        {
                            npc.position = caravan.position;
                            npc.current_activity = "caravan_trade".to_string();
                            self.spatial.upsert(tid, npc.position);
                        }
                    }
                }
            }
            self.caravans.insert(caravan_id, caravan);
        }

        // 7. Age and prune transient sounds and trails.
        for sound in &mut self.pending_sounds {
            sound.age_seconds += dt_f32;
        }
        self.pending_sounds.retain(|s| s.age_seconds <= 5.0);

        for trail in &mut self.active_trails {
            trail.age_seconds += dt_f32;
            trail.strength = (trail.strength - 0.001 * dt_f32).max(0.0);
        }
        self.active_trails
            .retain(|t| t.age_seconds <= 1800.0 && t.strength > 0.1);
    }

    fn handle_post_combat_deaths(&mut self, raid: &ActiveRaidState, sim_tick: u64) {
        for &participant_id in raid.attacker_ids.iter().chain(raid.defender_ids.iter()) {
            let Some(npc) = self.npcs.get_mut(&participant_id) else {
                continue;
            };
            if npc.alive {
                continue;
            }
            self.spatial.remove(participant_id);
            let transformed_to = self
                .species_defs
                .get(&npc.species)
                .and_then(|def| def.transforms_on_death_to.clone());
            if let Some(ref target_species) = transformed_to
                && npc.species != *target_species
            {
                npc.species = target_species.clone();
                if let Some(new_def) = self.species_defs.get(target_species) {
                    npc.alive = true;
                    npc.max_health = new_def.base_health;
                    npc.health = new_def.base_health;
                    npc.needs.health = 1.0;
                    npc.brain_graph_id = new_def.default_brain_graph_id.clone();
                    self.spatial.upsert(participant_id, npc.position);
                }
            }
            self.event_history.push(WorldSimEvent::NpcDied {
                sim_tick,
                npc_id: participant_id,
                transformed_to,
            });
        }
    }

    /// Advances the simulation by `secs` seconds using fixed steps from `self.clock.fixed_dt_seconds`.
    pub fn advance_seconds(&mut self, secs: f64) -> u64 {
        if !secs.is_finite() || secs <= 0.0 {
            return 0;
        }
        let step_dt = (self.clock.fixed_dt_seconds * self.clock.time_scale.max(0.001)).max(0.001);
        let steps = (secs / step_dt).round().max(1.0) as u64;
        for _ in 0..steps {
            self.step(step_dt);
        }
        steps
    }

    /// Clears dormant occupants in a specific settlement building and emits `BuildingCleared`.
    pub fn clear_building_occupants(
        &mut self,
        settlement_id: EntityUuid,
        building_id: EntityUuid,
    ) -> bool {
        let Some(settlement) = self.settlements.get_mut(&settlement_id) else {
            return false;
        };
        let Some(building) = settlement
            .buildings
            .iter_mut()
            .find(|b| b.building_id == building_id)
        else {
            return false;
        };
        building.clear_dormant_occupants(self.clock.tick);
        self.event_history.push(WorldSimEvent::BuildingCleared {
            sim_tick: self.clock.tick,
            settlement_id,
            building_id,
        });
        true
    }

    /// Promotes nearby `PopulationGroup`s, active raids, and `NpcRecord`s within `SimLod0`
    /// hysteresis range of `focus` into `AurexWorld` without duplicating any entity UUID.
    pub fn promote_to_active_3d(
        &mut self,
        ecs: &mut AurexWorld,
        focus: [f32; 3],
    ) -> EngineResult<Vec<EntityUuid>> {
        let mut promoted = Vec::new();
        let sim_tick = self.clock.tick;

        // 1. Split any PopulationGroup entering SimLod0..2 into individual NpcRecords.
        let group_ids: Vec<EntityUuid> = self.population_groups.keys().copied().collect();
        for group_id in group_ids {
            let Some(group) = self.population_groups.get_mut(&group_id) else {
                continue;
            };
            if group.is_split || group.count == 0 {
                continue;
            }
            let dist = distance_3d(group.position, focus);
            let next_lod = self.lod_config.evaluate(SimulationLod::Lod3GroupPool, dist);
            if next_lod != SimulationLod::Lod3GroupPool {
                let species_def = self
                    .species_defs
                    .get(&group.species)
                    .cloned()
                    .unwrap_or_else(|| {
                        SpeciesDefinition::new(group.species.clone(), group.species.0.clone())
                    });
                let spawned = group.split_into_individuals(&species_def, &mut self.rng);
                let spawned_count = spawned.len();
                for npc in spawned {
                    self.add_npc(npc);
                }
                self.event_history
                    .push(WorldSimEvent::PopulationGroupSplit {
                        sim_tick,
                        group_id,
                        spawned_count,
                    });
            }
        }

        // 2. Mid-raid promotion if any active raid overlaps focus chunk or radius.
        let focus_chunk =
            ChunkCoord::from_world_pos(focus[0], focus[2], ChunkCoord::DEFAULT_CHUNK_SIZE_METERS);
        let raid_ids: Vec<EntityUuid> = self.active_raids.keys().copied().collect();
        for raid_id in raid_ids {
            let Some(raid) = self.active_raids.get_mut(&raid_id) else {
                continue;
            };
            if !raid.active || raid.promoted_to_3d {
                continue;
            }
            let settlement_near = self
                .settlements
                .get(&raid.target_settlement)
                .is_some_and(|s| distance_3d(s.center, focus) <= self.lod_config.lod0_enter_m);
            if settlement_near {
                let target_chunk =
                    self.settlements
                        .get(&raid.target_settlement)
                        .map_or(focus_chunk, |s| {
                            ChunkCoord::from_world_pos(
                                s.center[0],
                                s.center[2],
                                ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
                            )
                        });
                let raid_promoted = self.raid_engine.promote_chunk_to_active_3d(
                    target_chunk,
                    raid,
                    &mut self.npcs,
                    &self.settlements,
                    ecs,
                )?;
                if !raid_promoted.is_empty() {
                    self.event_history.push(WorldSimEvent::RaidPromotedTo3D {
                        sim_tick,
                        raid_id,
                        promoted_entities: raid_promoted.clone(),
                    });
                    promoted.extend(raid_promoted);
                }
            }
        }

        // 3. Promote individual NPCs entering SimLod0Full3D into AurexWorld.
        let npc_ids: Vec<EntityUuid> = self.npcs.keys().copied().collect();
        for id in npc_ids {
            let Some(npc) = self.npcs.get_mut(&id) else {
                continue;
            };
            if !npc.alive {
                continue;
            }
            let dist = distance_3d(npc.position, focus);
            let next_lod = self.lod_config.evaluate(npc.authority.lod, dist);
            if next_lod == SimulationLod::Lod0Full3D {
                npc.authority.promote_to_active_3d();
                if ecs.identities.get_entity(npc.id).is_none() {
                    ecs.spawn_with_uuid(
                        npc.id,
                        npc.name.clone(),
                        Transform3D::from_translation(
                            npc.position[0],
                            npc.position[1],
                            npc.position[2],
                        ),
                    )?;
                    ecs.add_component(npc.id, "aurex.npc_link")?;
                    ecs.set_property(
                        npc.id,
                        "aurex.npc_link",
                        "npc_id",
                        PropertyValue::EntityRef(Some(npc.id)),
                    )?;
                    ecs.set_property(
                        npc.id,
                        "aurex.npc_link",
                        "brain_graph",
                        PropertyValue::String(npc.brain_graph_id.clone()),
                    )?;
                    promoted.push(npc.id);
                } else if !promoted.contains(&npc.id) {
                    promoted.push(npc.id);
                }
            } else {
                npc.authority.lod = next_lod;
            }
        }

        Ok(promoted)
    }

    /// Demotes distant active 3D NPCs back to background simulation (despawning from
    /// `AurexWorld` after syncing transform state) and merges `SimLod3` poolable NPCs
    /// back into their `PopulationGroup` conserving exact living population totals.
    pub fn demote_distant_to_background(
        &mut self,
        ecs: &mut AurexWorld,
        focus: [f32; 3],
    ) -> EngineResult<Vec<EntityUuid>> {
        let mut demoted = Vec::new();
        let sim_tick = self.clock.tick;
        let mut to_merge_by_group: BTreeMap<EntityUuid, Vec<EntityUuid>> = BTreeMap::new();

        let npc_ids: Vec<EntityUuid> = self.npcs.keys().copied().collect();
        for id in npc_ids {
            let Some(npc) = self.npcs.get_mut(&id) else {
                continue;
            };
            let dist = distance_3d(npc.position, focus);
            let next_lod = self.lod_config.evaluate(npc.authority.lod, dist);
            if next_lod != SimulationLod::Lod0Full3D {
                if npc.authority.state == AuthorityState::ActiveRuntime3D {
                    if let Some(entity) = ecs.identities.get_entity(npc.id)
                        && let Some(tf) = ecs.world.get::<Transform3D>(entity)
                    {
                        npc.position = tf.position;
                        npc.nav_region = ChunkCoord::from_world_pos(
                            tf.position[0],
                            tf.position[2],
                            ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
                        );
                        if npc.alive {
                            self.spatial.upsert(npc.id, npc.position);
                        }
                    }
                    ecs.despawn(npc.id);
                    npc.authority.demote_to_background(next_lod);
                    demoted.push(npc.id);
                } else {
                    npc.authority.lod = next_lod;
                }

                if next_lod == SimulationLod::Lod3GroupPool
                    && let Some(group_id) = npc.group_id
                    && self
                        .species_defs
                        .get(&npc.species)
                        .is_some_and(|s| s.group_poolable)
                {
                    to_merge_by_group.entry(group_id).or_default().push(id);
                }
            }
        }

        for (group_id, member_ids) in to_merge_by_group {
            let Some(group) = self.population_groups.get_mut(&group_id) else {
                continue;
            };
            let mut batch = Vec::with_capacity(member_ids.len());
            for member_id in member_ids {
                if let Some(npc) = self.npcs.remove(&member_id) {
                    self.spatial.remove(member_id);
                    batch.push(npc);
                }
            }
            let merged_count = group.merge_from_individuals(batch);
            if merged_count > 0 {
                self.event_history
                    .push(WorldSimEvent::PopulationGroupMerged {
                        sim_tick,
                        group_id,
                        merged_count,
                    });
            }
        }

        Ok(demoted)
    }

    /// Returns total living population across active/background individuals, pooled groups,
    /// and dormant building occupants.
    #[must_use]
    pub fn total_living_population(&self) -> u32 {
        let individual_alive = self.npcs.values().filter(|n| n.alive).count() as u32;
        let pooled_alive: u32 = self.population_groups.values().map(|g| g.count).sum();
        let dormant_alive: u32 = self
            .settlements
            .values()
            .flat_map(|s| s.buildings.iter())
            .map(|b| b.dormant_occupants_remaining)
            .sum();
        individual_alive
            .saturating_add(pooled_alive)
            .saturating_add(dormant_alive)
    }

    /// Computes a deterministic 64-bit FNV-1a hash of the complete simulation state via
    /// zero-allocation streaming JSON serialization.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let view = DeterministicHashView {
            clock: &self.clock,
            rng: &self.rng,
            rules: &self.rules,
            lod_config: &self.lod_config,
            npcs: &self.npcs,
            factions: &self.factions,
            settlements: &self.settlements,
            species_defs: &self.species_defs,
            population_groups: &self.population_groups,
            active_raids: &self.active_raids,
            caravans: &self.caravans,
            event_history: &self.event_history,
        };
        let mut hasher = Fnv1aWriter(0xcbf2_9ce4_8422_2325);
        let _ = serde_json::to_writer(&mut hasher, &view);
        hasher.0
    }

    /// Records a relational trust/friendship deed toward `npc_id` and recruits companion when earned.
    pub fn record_trust_interaction(
        &mut self,
        actor: EntityUuid,
        npc_id: EntityUuid,
        deed: TrustDeedKind,
    ) -> bool {
        let sim_tick = self.clock.tick;
        let Some(npc) = self.npcs.get_mut(&npc_id) else {
            return false;
        };
        if !npc.alive {
            return false;
        }
        let rec = npc.relationships.get_or_insert_default(actor);
        match deed {
            TrustDeedKind::Rescued => {
                rec.friendship += 0.30;
                rec.trust += 0.35;
                rec.loyalty += 0.30;
                rec.hostility -= 0.30;
                if !rec.shared_memories.contains(&"rescued".to_string()) {
                    rec.shared_memories.push("rescued".to_string());
                }
            }
            TrustDeedKind::Fed => {
                rec.friendship += 0.18;
                rec.trust += 0.20;
                rec.loyalty += 0.15;
                rec.hostility -= 0.10;
                npc.needs.hunger = (npc.needs.hunger + 0.35).min(1.0);
            }
            TrustDeedKind::Healed => {
                rec.friendship += 0.22;
                rec.trust += 0.28;
                rec.loyalty += 0.22;
                rec.hostility -= 0.15;
                npc.needs.health = (npc.needs.health + 0.35).min(1.0);
                npc.health = (npc.health + npc.max_health * 0.25).min(npc.max_health);
            }
            TrustDeedKind::GiftedItem => {
                rec.friendship += 0.15;
                rec.trust += 0.15;
                rec.loyalty += 0.10;
                rec.hostility -= 0.10;
            }
            TrustDeedKind::DefendedInCombat => {
                rec.friendship += 0.25;
                rec.trust += 0.30;
                rec.loyalty += 0.25;
                rec.hostility -= 0.25;
            }
            TrustDeedKind::Betrayed => {
                rec.friendship -= 0.50;
                rec.trust -= 0.65;
                rec.loyalty -= 0.60;
                rec.hostility += 0.75;
                if npc.recruited_companion_of == Some(actor) {
                    npc.recruited_companion_of = None;
                }
            }
        }
        rec.clamp_all();
        if rec.trust >= 0.80 && rec.loyalty >= 0.70 && npc.recruited_companion_of.is_none() {
            npc.recruited_companion_of = Some(actor);
            self.event_history.push(WorldSimEvent::CompanionRecruited {
                sim_tick,
                npc_id,
                leader_id: actor,
            });
            return true;
        }
        npc.recruited_companion_of == Some(actor)
    }

    /// Deepens romance and commits two living NPCs as partners when mutual bond is strong.
    pub fn form_partnership(&mut self, a: EntityUuid, b: EntityUuid, romance_boost: f32) -> bool {
        if a == b {
            return false;
        }
        let a_alive = self.npcs.get(&a).is_some_and(|n| n.alive);
        let b_alive = self.npcs.get(&b).is_some_and(|n| n.alive);
        if !a_alive || !b_alive {
            return false;
        }
        let delta = romance_boost.max(0.0);
        let mut a_rom = 0.0f32;
        let mut b_rom = 0.0f32;
        if let Some(npc_a) = self.npcs.get_mut(&a) {
            let r = npc_a.relationships.get_or_insert_default(b);
            r.romance += delta;
            r.family_bond += delta * 0.5;
            r.loyalty += delta * 0.4;
            r.clamp_all();
            a_rom = r.romance;
        }
        if let Some(npc_b) = self.npcs.get_mut(&b) {
            let r = npc_b.relationships.get_or_insert_default(a);
            r.romance += delta;
            r.family_bond += delta * 0.5;
            r.loyalty += delta * 0.4;
            r.clamp_all();
            b_rom = r.romance;
        }
        if a_rom >= 0.75 && b_rom >= 0.75 {
            if let Some(npc_a) = self.npcs.get_mut(&a) {
                npc_a.partner = Some(b);
            }
            if let Some(npc_b) = self.npcs.get_mut(&b) {
                npc_b.partner = Some(a);
            }
            return true;
        }
        false
    }

    /// Spawns a new generation offspring NPC inheriting blended traits from two living parents.
    pub fn spawn_offspring(
        &mut self,
        parent_a: EntityUuid,
        parent_b: EntityUuid,
        child_name: impl Into<String>,
    ) -> Option<EntityUuid> {
        let pa = self.npcs.get(&parent_a)?.clone();
        let pb = self.npcs.get(&parent_b)?.clone();
        if !pa.alive || !pb.alive {
            return None;
        }
        let child_id = EntityUuid::from_seed_and_index(
            self.rng.next_u64(),
            (self.npcs.len() as u64).saturating_add(1),
        );
        let mut tpl = crate::npc::NpcTemplate {
            species: pa.species.clone(),
            ..Default::default()
        };
        tpl.personality_baseline.courage =
            ((pa.personality.courage + pb.personality.courage) * 0.5).clamp(0.0, 1.0);
        tpl.personality_baseline.empathy =
            ((pa.personality.empathy + pb.personality.empathy) * 0.5).clamp(0.0, 1.0);
        tpl.personality_baseline.loyalty =
            ((pa.personality.loyalty + pb.personality.loyalty) * 0.5).clamp(0.0, 1.0);
        tpl.personality_baseline.curiosity =
            ((pa.personality.curiosity + pb.personality.curiosity) * 0.5).clamp(0.0, 1.0);
        tpl.age_range = (0, 0);

        let mut child =
            make_npc_from_entity(child_id, child_name, pa.species.clone(), pa.position, &tpl);
        child.age = 0;
        child.faction = pa.faction;
        child.home_settlement = pa.home_settlement;
        child.parents = vec![parent_a, parent_b];
        for p_id in [parent_a, parent_b] {
            let r = child.relationships.get_or_insert_default(p_id);
            r.family_bond = 0.9;
            r.trust = 0.9;
            r.loyalty = 0.9;
            r.clamp_all();
        }
        if let Some(p) = self.npcs.get_mut(&parent_a) {
            p.children.push(child_id);
            p.relationships.get_or_insert_default(child_id).family_bond = 0.95;
        }
        if let Some(p) = self.npcs.get_mut(&parent_b) {
            p.children.push(child_id);
            p.relationships.get_or_insert_default(child_id).family_bond = 0.95;
        }
        self.add_npc(child);
        self.event_history.push(WorldSimEvent::OffspringBorn {
            sim_tick: self.clock.tick,
            child_id,
            parents: vec![parent_a, parent_b],
        });
        Some(child_id)
    }

    /// Advances chronological age for all living NPCs.
    pub fn advance_year_aging(&mut self, years: u32) {
        if years == 0 {
            return;
        }
        for npc in self.npcs.values_mut() {
            if npc.alive {
                npc.age = npc.age.saturating_add(years);
            }
        }
    }

    /// Commissions a new organic trade caravan from living settlement/faction traders.
    pub fn commission_caravan(
        &mut self,
        faction_id: FactionId,
        origin_settlement: EntityUuid,
        destination_settlement: EntityUuid,
        trader_ids: Vec<EntityUuid>,
        inventory: BTreeMap<String, u32>,
    ) -> EngineResult<EntityUuid> {
        let living: Vec<EntityUuid> = trader_ids
            .into_iter()
            .filter(|id| self.npcs.get(id).is_some_and(|n| n.alive))
            .collect();
        if living.is_empty() {
            return Err(EngineError::validation(
                "Cannot commission trade caravan without living traders",
            ));
        }
        let origin_pos = self
            .settlements
            .get(&origin_settlement)
            .map_or([0.0, 0.0, 0.0], |s| s.center);
        let caravan_id = EntityUuid::from_seed_and_index(
            self.rng.next_u64(),
            (self.caravans.len() as u64).saturating_add(1),
        );
        self.caravans.insert(
            caravan_id,
            TradeCaravan::new(
                caravan_id,
                faction_id,
                origin_settlement,
                destination_settlement,
                living,
                origin_pos,
                inventory,
            ),
        );
        Ok(caravan_id)
    }

    /// Evaluates faction leadership and runs succession or splintering if leader is dead/missing.
    pub fn resolve_faction_succession(&mut self, faction_id: FactionId) -> Option<EntityUuid> {
        let sim_tick = self.clock.tick;
        let faction = self.factions.get(&faction_id)?;
        if let Some(cur_leader) = faction.leader
            && self.npcs.get(&cur_leader).is_some_and(|n| n.alive)
        {
            return Some(cur_leader);
        }

        let mut best: Option<(EntityUuid, f32)> = None;
        let mut morale_sum = 0.0f32;
        let mut living_count = 0usize;
        for &member_id in &faction.members {
            if let Some(npc) = self.npcs.get(&member_id)
                && npc.alive
            {
                living_count += 1;
                morale_sum += npc.needs.morale;
                let score = npc.personality.loyalty + npc.personality.courage + npc.needs.morale;
                if best.is_none_or(|(_, s)| score > s) {
                    best = Some((member_id, score));
                }
            }
        }

        let avg_morale = if living_count > 0 {
            morale_sum / living_count as f32
        } else {
            0.0
        };
        let splintered = living_count >= 2 && avg_morale < 0.25;
        let new_leader = if splintered {
            None
        } else {
            best.map(|(id, _)| id)
        };
        if let Some(f) = self.factions.get_mut(&faction_id) {
            f.leader = new_leader;
        }
        self.event_history
            .push(WorldSimEvent::FactionLeaderSucceeded {
                sim_tick,
                faction_id,
                new_leader,
                splintered,
            });
        new_leader
    }

    /// Converts dormant occupants inside an uncleared building into active persistent `NpcRecord`s.
    pub fn awaken_dormant_in_building(
        &mut self,
        settlement_id: EntityUuid,
        building_id: EntityUuid,
        max_awaken: u32,
    ) -> Vec<EntityUuid> {
        if max_awaken == 0 {
            return Vec::new();
        }
        let sim_tick = self.clock.tick;
        let mut requests: Vec<(SpeciesId, u32, [f32; 3])> = Vec::new();
        if let Some(settlement) = self.settlements.get_mut(&settlement_id)
            && let Some(building) = settlement
                .buildings
                .iter_mut()
                .find(|b| b.building_id == building_id)
        {
            if building.cleared || building.dormant_occupants_remaining == 0 {
                return Vec::new();
            }
            let mut remaining_budget = max_awaken;
            if building.population_slots.is_empty() {
                let take = building.dormant_occupants_remaining.min(remaining_budget);
                building.dormant_occupants_remaining -= take;
                building.cleared = building.dormant_occupants_remaining == 0;
                if take > 0 {
                    requests.push((SpeciesId::new("human"), take, building.position));
                }
            } else {
                for slot in &mut building.population_slots {
                    if remaining_budget == 0 {
                        break;
                    }
                    let take = slot.dormant_count.min(remaining_budget);
                    if take > 0 {
                        slot.dormant_count -= take;
                        remaining_budget -= take;
                        if slot.dormant_count == 0 {
                            slot.cleared = true;
                            slot.cleared_at_tick = Some(sim_tick);
                        }
                        requests.push((slot.species.clone(), take, building.position));
                    }
                }
                building.sync_dormant_totals();
            }
        }

        let mut awakened_ids = Vec::new();
        for (species, count, base_pos) in requests {
            let mut tpl = crate::npc::NpcTemplate {
                species: species.clone(),
                ..Default::default()
            };
            if let Some(def) = self.species_defs.get(&species) {
                tpl.base_health = def.base_health;
                tpl.base_speed_mps = def.base_speed_mps;
                tpl.brain_graph_id = def.default_brain_graph_id.clone();
            }
            for i in 0..count {
                let npc_id = EntityUuid::from_seed_and_index(
                    self.rng.next_u64(),
                    (self.npcs.len() as u64).saturating_add(u64::from(i) + 1),
                );
                let pos = [base_pos[0] + (i as f32) * 1.2, base_pos[1], base_pos[2]];
                let mut npc = make_npc_from_entity(
                    npc_id,
                    format!(
                        "Awakened_{}",
                        npc_id.to_string().chars().take(6).collect::<String>()
                    ),
                    species.clone(),
                    pos,
                    &tpl,
                );
                npc.home_settlement = Some(settlement_id);
                npc.current_activity = "awakened_investigate".to_string();
                self.add_npc(npc);
                awakened_ids.push(npc_id);
            }
        }
        if !awakened_ids.is_empty() {
            self.event_history
                .push(WorldSimEvent::DormantOccupantsAwakened {
                    sim_tick,
                    settlement_id,
                    building_id,
                    awakened_ids: awakened_ids.clone(),
                });
        }
        awakened_ids
    }
}

struct Fnv1aWriter(u64);

impl Write for Fnv1aWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut hash = self.0;
        for &byte in buf {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = hash;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct NpcStepEvalCtx<'a> {
    sim_tick: u64,
    dt_hours: f32,
    is_night: bool,
    step_base_seed: u64,
    npcs: &'a BTreeMap<EntityUuid, NpcRecord>,
    spatial: &'a SpatialHashGrid,
    factions: &'a BTreeMap<FactionId, FactionRecord>,
    species_defs: &'a BTreeMap<SpeciesId, SpeciesDefinition>,
    brain_graphs: &'a BTreeMap<String, BrainGraph>,
    default_graph: &'a BrainGraph,
    evaluator: &'a BrainEvaluator,
    perception_engine: &'a PerceptionEngine,
    pending_sounds: &'a [SoundEmission],
    active_trails: &'a [TrailSignal],
    concealed_buildings: &'a [PerceivedTarget],
    environment: &'a EnvironmentFactors,
    rules: &'a EmergentWorldRules,
    custom_brain_registry: &'a CustomBrainRegistry,
}

struct NpcStepDelta {
    id: EntityUuid,
    updated_npc: NpcRecord,
    newly_discovered_bases: Vec<EntityUuid>,
    betrayed_faction: Option<FactionId>,
    betrayal_risk: f32,
    rumor_partner: Option<EntityUuid>,
}

fn evaluate_npc_parallel(
    id: EntityUuid,
    ctx: &NpcStepEvalCtx<'_>,
    neighbors_buf: &mut Vec<(EntityUuid, f32)>,
) -> NpcStepDelta {
    let npc_snapshot = match ctx.npcs.get(&id) {
        Some(n) => n.clone(),
        None => {
            return NpcStepDelta {
                id,
                updated_npc: NpcRecord::default_placeholder(id),
                newly_discovered_bases: Vec::new(),
                betrayed_faction: None,
                betrayal_risk: 0.0,
                rumor_partner: None,
            };
        }
    };

    let sense_radius = npc_snapshot
        .perception_vision_m
        .max(npc_snapshot.perception_hearing_m)
        .max(10.0);
    ctx.spatial
        .query_radius_into(npc_snapshot.position, sense_radius, neighbors_buf);

    let mut targets = Vec::new();
    let mut nearby_ally_count = 0usize;
    let mut nearby_hostile: Option<EntityUuid> = None;
    let mut nearby_threat_level = 0.0_f32;
    let mut rumor_partner: Option<EntityUuid> = None;

    for &(other_id, dist) in neighbors_buf.iter() {
        if other_id == id {
            continue;
        }
        if let Some(other) = ctx.npcs.get(&other_id) {
            if !other.alive {
                continue;
            }
            targets.push(PerceivedTarget {
                id: other.id,
                position: other.position,
                is_concealed_base: false,
                stealth_factor: other.stealth_factor,
                noise_db: if other.destination.is_some() {
                    42.0
                } else {
                    20.0
                },
                occluded_by_terrain_or_walls: false,
                faction: other.faction,
            });

            let is_hostile = match (npc_snapshot.faction, other.faction) {
                (Some(f1), Some(f2)) if f1 != f2 => ctx
                    .factions
                    .get(&f1)
                    .and_then(|f| f.diplomacy.get(&f2))
                    .is_some_and(|d| d.at_war),
                _ => false,
            };

            if is_hostile {
                if nearby_hostile.is_none() {
                    nearby_hostile = Some(other.id);
                }
                let prox = (1.0 - (dist / sense_radius).clamp(0.0, 1.0)) * 0.8 + 0.2;
                nearby_threat_level = nearby_threat_level.max(prox);
            } else if npc_snapshot.faction.is_some() && npc_snapshot.faction == other.faction {
                nearby_ally_count += 1;
                if dist <= 10.0 && rumor_partner.is_none() {
                    rumor_partner = Some(other.id);
                }
            }
        }
    }

    for cb in ctx.concealed_buildings {
        let dx = cb.position[0] - npc_snapshot.position[0];
        let dy = cb.position[1] - npc_snapshot.position[1];
        let dz = cb.position[2] - npc_snapshot.position[2];
        if dx * dx + dy * dy + dz * dz <= sense_radius * sense_radius {
            targets.push(cb.clone());
        }
    }

    let mut updated_npc = npc_snapshot;
    let perception_outcome = ctx.perception_engine.evaluate_perception(
        &mut updated_npc,
        &targets,
        ctx.pending_sounds,
        ctx.active_trails,
        ctx.environment,
        ctx.rules,
        ctx.sim_tick,
    );

    let mut betrayal_risk = 0.0_f32;
    if let Some(f_id) = updated_npc.faction
        && let Some(leader_id) = ctx.factions.get(&f_id).and_then(|f| f.leader)
        && leader_id != id
    {
        betrayal_risk = updated_npc.relationships.evaluate_betrayal_risk(
            leader_id,
            &updated_npc.personality,
            &updated_npc.needs,
        );
    }

    let species_def = ctx.species_defs.get(&updated_npc.species);
    let brain_ctx = BrainContext {
        sim_tick: ctx.sim_tick,
        nearby_threat_level,
        nearby_ally_count,
        nearby_hostile,
        nearby_food_available: updated_npc.inventory.get("rations").copied().unwrap_or(0) > 0,
        nearby_water_available: updated_npc.inventory.get("water").copied().unwrap_or(0) > 0,
        nearby_trade_partner: rumor_partner.is_some(),
        is_night: ctx.is_night,
        betrayal_risk,
        species_pack_behavior: species_def.is_some_and(|s| s.pack_behavior),
        species_nocturnal_boost: species_def.map_or(1.0, |s| s.nocturnal_boost),
        species_can_use_tools: species_def.is_none_or(|s| s.can_use_tools),
    };

    let npc_seed = ctx.step_base_seed
        ^ ctx.sim_tick.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (id.0.as_u128() as u64);
    let mut local_rng = DeterministicRng::from_seed(npc_seed.max(1));

    let graph = ctx
        .brain_graphs
        .get(&updated_npc.brain_graph_id)
        .unwrap_or(ctx.default_graph);
    let trace = ctx.evaluator.evaluate(
        graph,
        &updated_npc,
        &brain_ctx,
        &mut local_rng,
        Some(ctx.custom_brain_registry),
    );
    updated_npc.current_activity = trace.chosen_action.clone();
    updated_npc.last_decision = Some(trace);

    let mut betrayed_faction = None;
    match updated_npc.current_activity.as_str() {
        "eat" => {
            if let Some(qty) = updated_npc.inventory.get_mut("rations")
                && *qty > 0
            {
                *qty -= 1;
                updated_npc.needs.hunger = (updated_npc.needs.hunger + 0.45).clamp(0.0, 1.0);
            }
        }
        "drink" => {
            if let Some(qty) = updated_npc.inventory.get_mut("water")
                && *qty > 0
            {
                *qty -= 1;
                updated_npc.needs.thirst = (updated_npc.needs.thirst + 0.55).clamp(0.0, 1.0);
            }
        }
        "sleep" => {
            updated_npc.needs.fatigue =
                (updated_npc.needs.fatigue + 0.20 * ctx.dt_hours.max(0.25)).clamp(0.0, 1.0);
        }
        "wander" | "explore" => {
            if updated_npc.destination.is_none() {
                let ox = local_rng.range_f32(-24.0, 24.0);
                let oz = local_rng.range_f32(-24.0, 24.0);
                updated_npc.destination = Some([
                    updated_npc.position[0] + ox,
                    updated_npc.position[1],
                    updated_npc.position[2] + oz,
                ]);
            }
        }
        "betray" => {
            betrayed_faction = updated_npc.faction.take();
        }
        _ => {}
    }

    NpcStepDelta {
        id,
        updated_npc,
        newly_discovered_bases: perception_outcome.newly_discovered_bases,
        betrayed_faction,
        betrayal_risk,
        rumor_partner,
    }
}

fn distance_3d(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

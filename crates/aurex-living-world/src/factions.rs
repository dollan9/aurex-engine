#![forbid(unsafe_code)]

use crate::npc::NpcRecord;
use aurex_core::{
    ChunkCoord, DeterministicRng, EngineResult, EntityUuid, FactionId, SpeciesId, StructuralPartId,
};
use aurex_ecs::{AurexWorld, PropertyValue, Transform3D};
use aurex_scene::StructuralPartRecord;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Bilateral diplomatic state between two autonomous factions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DiplomacyState {
    pub relation: f32,
    pub at_war: bool,
    pub trade_pact: bool,
    pub alliance: bool,
}

impl Default for DiplomacyState {
    fn default() -> Self {
        Self {
            relation: 0.0,
            at_war: false,
            trade_pact: false,
            alliance: false,
        }
    }
}

/// Autonomous faction with territory, leadership, stockpiles, ideology, and diplomacy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactionRecord {
    pub id: FactionId,
    pub name: String,
    pub leader: Option<EntityUuid>,
    pub members: Vec<EntityUuid>,
    pub territories: Vec<ChunkCoord>,
    pub stockpiles: BTreeMap<String, u32>,
    pub ideology: String,
    pub diplomacy: BTreeMap<FactionId, DiplomacyState>,
    pub is_player_faction: bool,
}

impl FactionRecord {
    #[must_use]
    pub fn new(id: FactionId, name: impl Into<String>, ideology: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            leader: None,
            members: Vec::new(),
            territories: Vec::new(),
            stockpiles: BTreeMap::new(),
            ideology: ideology.into(),
            diplomacy: BTreeMap::new(),
            is_player_faction: false,
        }
    }

    pub fn add_member(&mut self, member_id: EntityUuid) {
        if !self.members.contains(&member_id) {
            self.members.push(member_id);
        }
    }

    pub fn remove_member(&mut self, member_id: EntityUuid) {
        self.members.retain(|id| *id != member_id);
        if self.leader == Some(member_id) {
            self.leader = None;
        }
    }

    pub fn set_war_with(&mut self, other: FactionId, at_war: bool) {
        let state = self.diplomacy.entry(other).or_default();
        state.at_war = at_war;
        if at_war {
            state.alliance = false;
            state.trade_pact = false;
            state.relation = state.relation.min(-0.5);
        }
    }
}

/// Data-driven dormant occupant slot inside a building (for sleeper or sheltering species).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildingPopulationSlot {
    pub species: SpeciesId,
    pub dormant_count: u32,
    pub max_capacity: u32,
    pub cleared: bool,
    pub cleared_at_tick: Option<u64>,
}

impl BuildingPopulationSlot {
    #[must_use]
    pub fn new(species: SpeciesId, dormant_count: u32, max_capacity: u32) -> Self {
        Self {
            species,
            dormant_count,
            max_capacity: max_capacity.max(dormant_count),
            cleared: dormant_count == 0,
            cleared_at_tick: None,
        }
    }
}

/// Persistent building record tracking structural parts, concealment, and dormant occupants.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildingRecord {
    pub building_id: EntityUuid,
    pub name: String,
    pub position: [f32; 3],
    pub chunk: ChunkCoord,
    pub structural_parts: Vec<StructuralPartRecord>,
    pub dormant_occupants_remaining: u32,
    pub cleared: bool,
    pub population_slots: Vec<BuildingPopulationSlot>,
    pub is_concealed: bool,
    pub stealth_factor: f32,
}

impl BuildingRecord {
    #[must_use]
    pub fn new(
        building_id: EntityUuid,
        name: impl Into<String>,
        position: [f32; 3],
        structural_parts: Vec<StructuralPartRecord>,
        dormant_occupants_remaining: u32,
    ) -> Self {
        Self {
            building_id,
            name: name.into(),
            position,
            chunk: ChunkCoord::from_world_pos(
                position[0],
                position[2],
                ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
            ),
            structural_parts,
            dormant_occupants_remaining,
            cleared: dormant_occupants_remaining == 0,
            population_slots: Vec::new(),
            is_concealed: false,
            stealth_factor: 0.0,
        }
    }

    pub fn add_population_slot(&mut self, slot: BuildingPopulationSlot) {
        self.population_slots.push(slot);
        self.sync_dormant_totals();
    }

    pub fn sync_dormant_totals(&mut self) {
        if !self.population_slots.is_empty() {
            self.dormant_occupants_remaining =
                self.population_slots.iter().map(|s| s.dormant_count).sum();
            self.cleared = self.dormant_occupants_remaining == 0;
        }
    }

    /// Permanently clears dormant occupants until natural migration or explicit repopulation.
    pub fn clear_dormant_occupants(&mut self, sim_tick: u64) {
        self.dormant_occupants_remaining = 0;
        self.cleared = true;
        for slot in &mut self.population_slots {
            slot.dormant_count = 0;
            slot.cleared = true;
            slot.cleared_at_tick = Some(sim_tick);
        }
    }

    /// Repopulates a building through natural migration (never automatic respawn).
    pub fn migrate_occupants_in(&mut self, species: &SpeciesId, incoming: u32) -> u32 {
        if incoming == 0 {
            return 0;
        }
        let accepted = if let Some(slot) = self
            .population_slots
            .iter_mut()
            .find(|s| s.species == *species)
        {
            let room = slot.max_capacity.saturating_sub(slot.dormant_count);
            let added = incoming.min(room);
            slot.dormant_count = slot.dormant_count.saturating_add(added);
            if slot.dormant_count > 0 {
                slot.cleared = false;
                slot.cleared_at_tick = None;
            }
            added
        } else {
            self.population_slots.push(BuildingPopulationSlot::new(
                species.clone(),
                incoming,
                incoming.max(8),
            ));
            incoming
        };
        self.sync_dormant_totals();
        accepted
    }

    /// Applies damage to a specific `StructuralPartId` inside this building.
    pub fn damage_part(&mut self, part_id: StructuralPartId, damage: f32) -> Option<f32> {
        if !damage.is_finite() || damage <= 0.0 {
            return None;
        }
        let part = self
            .structural_parts
            .iter_mut()
            .find(|p| p.part_id == part_id)?;
        part.health = (part.health - damage).max(0.0);
        if part.health <= 0.0 {
            part.destroyed = true;
        }
        Some(part.health)
    }
}

/// Autonomous settlement with buildings, farms, defense level, and target population.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettlementRecord {
    pub id: EntityUuid,
    pub name: String,
    pub owner_faction: Option<FactionId>,
    pub center: [f32; 3],
    pub buildings: Vec<BuildingRecord>,
    pub farms: u32,
    pub defense_level: f32,
    pub population_target: u32,
}

impl SettlementRecord {
    #[must_use]
    pub fn new(
        id: EntityUuid,
        name: impl Into<String>,
        owner_faction: Option<FactionId>,
        center: [f32; 3],
    ) -> Self {
        Self {
            id,
            name: name.into(),
            owner_faction,
            center,
            buildings: Vec::new(),
            farms: 1,
            defense_level: 1.0,
            population_target: 12,
        }
    }
}

/// Persistent state for a multi-round raid that can execute offscreen or be promoted mid-raid
/// to full `SimLod0Full3D` inside `AurexWorld`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveRaidState {
    pub raid_id: EntityUuid,
    pub attacker_faction: FactionId,
    pub defender_faction: Option<FactionId>,
    pub target_settlement: EntityUuid,
    pub target_building: Option<EntityUuid>,
    pub attacker_ids: Vec<EntityUuid>,
    pub defender_ids: Vec<EntityUuid>,
    pub rounds_elapsed: u32,
    pub max_rounds: u32,
    pub active: bool,
    pub promoted_to_3d: bool,
    pub casualties: u32,
    pub permanent_deaths: u32,
    pub ammo_expended: u32,
    pub loot_transferred: BTreeMap<String, u32>,
    pub damaged_parts: Vec<(StructuralPartId, f32)>,
}

impl ActiveRaidState {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        raid_id: EntityUuid,
        attacker_faction: FactionId,
        defender_faction: Option<FactionId>,
        target_settlement: EntityUuid,
        target_building: Option<EntityUuid>,
        attacker_ids: Vec<EntityUuid>,
        defender_ids: Vec<EntityUuid>,
        max_rounds: u32,
    ) -> Self {
        Self {
            raid_id,
            attacker_faction,
            defender_faction,
            target_settlement,
            target_building,
            attacker_ids,
            defender_ids,
            rounds_elapsed: 0,
            max_rounds: max_rounds.max(1),
            active: true,
            promoted_to_3d: false,
            casualties: 0,
            permanent_deaths: 0,
            ammo_expended: 0,
            loot_transferred: BTreeMap::new(),
            damaged_parts: Vec::new(),
        }
    }
}

/// Summary metrics produced by a single offscreen raid combat round.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RaidRoundOutcome {
    pub round: u32,
    pub attacker_casualties: u32,
    pub defender_casualties: u32,
    pub permanent_deaths: u32,
    pub ammo_expended: u32,
    pub loot_transferred: BTreeMap<String, u32>,
    pub structural_damage: Vec<(StructuralPartId, f32)>,
    pub raid_finished: bool,
}

/// Multi-round offscreen raid resolver that modifies health, permanent deaths, ammo/loot,
/// structural parts, and supports mid-raid promotion to `SimLod0` with zero duplication.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffscreenRaidEngine;

impl OffscreenRaidEngine {
    /// Resolves one tactical round of an active offscreen raid.
    pub fn step_raid_round(
        &self,
        raid: &mut ActiveRaidState,
        npcs: &mut BTreeMap<EntityUuid, NpcRecord>,
        factions: &mut BTreeMap<FactionId, FactionRecord>,
        settlements: &mut BTreeMap<EntityUuid, SettlementRecord>,
        rng: &mut DeterministicRng,
    ) -> RaidRoundOutcome {
        let mut outcome = RaidRoundOutcome::default();
        if !raid.active || raid.promoted_to_3d {
            outcome.raid_finished = !raid.active;
            return outcome;
        }

        raid.rounds_elapsed = raid.rounds_elapsed.saturating_add(1);
        outcome.round = raid.rounds_elapsed;

        let living_attackers: Vec<EntityUuid> = raid
            .attacker_ids
            .iter()
            .copied()
            .filter(|id| npcs.get(id).is_some_and(|n| n.alive))
            .collect();
        let living_defenders: Vec<EntityUuid> = raid
            .defender_ids
            .iter()
            .copied()
            .filter(|id| npcs.get(id).is_some_and(|n| n.alive))
            .collect();

        if living_attackers.is_empty() || living_defenders.is_empty() {
            raid.active = false;
            outcome.raid_finished = true;
            return outcome;
        }

        let defense_bonus = settlements
            .get(&raid.target_settlement)
            .map_or(1.0, |s| s.defense_level.max(0.5));

        // 1. Both sides expend ammunition and trade fire.
        let mut attacker_power = 0.0_f32;
        for &att_id in &living_attackers {
            if let Some(att) = npcs.get_mut(&att_id) {
                let ammo = att.inventory.get("ammo").copied().unwrap_or(0);
                let spent = ammo.min(3);
                if spent > 0 {
                    att.inventory.insert("ammo".to_string(), ammo - spent);
                    outcome.ammo_expended = outcome.ammo_expended.saturating_add(spent);
                    raid.ammo_expended = raid.ammo_expended.saturating_add(spent);
                }
                let combat_skill = att.skills.get("combat").copied().unwrap_or(0.3);
                let ammo_mult = if spent > 0 { 1.4 } else { 0.65 };
                attacker_power += (16.0 + combat_skill * 22.0) * ammo_mult;
                att.current_activity = "raiding".to_string();
            }
        }

        let mut defender_power = 0.0_f32;
        for &def_id in &living_defenders {
            if let Some(def) = npcs.get_mut(&def_id) {
                let ammo = def.inventory.get("ammo").copied().unwrap_or(0);
                let spent = ammo.min(3);
                if spent > 0 {
                    def.inventory.insert("ammo".to_string(), ammo - spent);
                    outcome.ammo_expended = outcome.ammo_expended.saturating_add(spent);
                    raid.ammo_expended = raid.ammo_expended.saturating_add(spent);
                }
                let combat_skill = def.skills.get("combat").copied().unwrap_or(0.3);
                let ammo_mult = if spent > 0 { 1.4 } else { 0.65 };
                defender_power += (16.0 + combat_skill * 22.0) * ammo_mult * defense_bonus;
                def.current_activity = "defending_raid".to_string();
            }
        }

        // 2. Apply damage to defenders.
        let dmg_per_defender =
            (attacker_power / living_defenders.len() as f32) * rng.range_f32(0.75, 1.35);
        for &def_id in &living_defenders {
            if let Some(def) = npcs.get_mut(&def_id) {
                let roll = dmg_per_defender * rng.range_f32(0.7, 1.3);
                def.health = (def.health - roll).max(0.0);
                def.needs.health = (def.health / def.max_health.max(1.0)).clamp(0.0, 1.0);
                def.needs.safety = (def.needs.safety - 0.25).clamp(0.0, 1.0);
                if roll >= 10.0 {
                    outcome.defender_casualties = outcome.defender_casualties.saturating_add(1);
                    raid.casualties = raid.casualties.saturating_add(1);
                }
                if def.health <= 0.0 {
                    def.alive = false;
                    def.current_activity = "dead".to_string();
                    outcome.permanent_deaths = outcome.permanent_deaths.saturating_add(1);
                    raid.permanent_deaths = raid.permanent_deaths.saturating_add(1);
                }
            }
        }

        // 3. Apply return damage to attackers.
        let dmg_per_attacker =
            (defender_power / living_attackers.len() as f32) * rng.range_f32(0.75, 1.35);
        for &att_id in &living_attackers {
            if let Some(att) = npcs.get_mut(&att_id) {
                let roll = dmg_per_attacker * rng.range_f32(0.7, 1.3);
                att.health = (att.health - roll).max(0.0);
                att.needs.health = (att.health / att.max_health.max(1.0)).clamp(0.0, 1.0);
                att.needs.safety = (att.needs.safety - 0.20).clamp(0.0, 1.0);
                if roll >= 10.0 {
                    outcome.attacker_casualties = outcome.attacker_casualties.saturating_add(1);
                    raid.casualties = raid.casualties.saturating_add(1);
                }
                if att.health <= 0.0 {
                    att.alive = false;
                    att.current_activity = "dead".to_string();
                    outcome.permanent_deaths = outcome.permanent_deaths.saturating_add(1);
                    raid.permanent_deaths = raid.permanent_deaths.saturating_add(1);
                }
            }
        }

        // 4. Apply persistent structural damage to target settlement building parts.
        if let Some(settlement) = settlements.get_mut(&raid.target_settlement) {
            let target_building = if let Some(b_id) = raid.target_building {
                settlement
                    .buildings
                    .iter_mut()
                    .find(|b| b.building_id == b_id)
            } else {
                settlement.buildings.first_mut()
            };

            if let Some(building) = target_building
                && !building.structural_parts.is_empty()
            {
                let intact_indices: Vec<usize> = building
                    .structural_parts
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| !p.destroyed)
                    .map(|(idx, _)| idx)
                    .collect();

                if !intact_indices.is_empty() {
                    let pick = intact_indices[rng.range_u64(intact_indices.len() as u64) as usize];
                    let part_id = building.structural_parts[pick].part_id;
                    let struct_dmg = (attacker_power * 0.45 * rng.range_f32(0.8, 1.2)).max(8.0);
                    building.damage_part(part_id, struct_dmg);
                    outcome.structural_damage.push((part_id, struct_dmg));
                    raid.damaged_parts.push((part_id, struct_dmg));
                }
            }
        }

        // 5. Loot transfer when attacker power overwhelms or breaches defenses.
        if attacker_power > defender_power * 0.8
            && let Some(def_faction_id) = raid.defender_faction
            && let Some(def_faction) = factions.get_mut(&def_faction_id)
        {
            let mut stolen: BTreeMap<String, u32> = BTreeMap::new();
            let keys: Vec<String> = def_faction.stockpiles.keys().cloned().collect();
            for key in keys {
                if let Some(avail) = def_faction.stockpiles.get_mut(&key)
                    && *avail > 0
                {
                    let take = (*avail).min(2);
                    *avail -= take;
                    *stolen.entry(key.clone()).or_insert(0) += take;
                }
            }
            if !stolen.is_empty()
                && let Some(att_faction) = factions.get_mut(&raid.attacker_faction)
            {
                for (item, qty) in &stolen {
                    *att_faction.stockpiles.entry(item.clone()).or_insert(0) += *qty;
                    *outcome.loot_transferred.entry(item.clone()).or_insert(0) += *qty;
                    *raid.loot_transferred.entry(item.clone()).or_insert(0) += *qty;
                }
            }
        }

        let any_attacker_alive = raid
            .attacker_ids
            .iter()
            .any(|id| npcs.get(id).is_some_and(|n| n.alive));
        let any_defender_alive = raid
            .defender_ids
            .iter()
            .any(|id| npcs.get(id).is_some_and(|n| n.alive));

        if !any_attacker_alive || !any_defender_alive || raid.rounds_elapsed >= raid.max_rounds {
            raid.active = false;
            outcome.raid_finished = true;
        }

        outcome
    }

    /// Promotes an in-progress raid in `chunk` from offscreen simulation into `SimLod0` inside
    /// `AurexWorld`, preserving existing `EntityUuid`s and guaranteeing zero duplicate entities.
    pub fn promote_chunk_to_active_3d(
        &self,
        chunk: ChunkCoord,
        raid: &mut ActiveRaidState,
        npcs: &mut BTreeMap<EntityUuid, NpcRecord>,
        settlements: &BTreeMap<EntityUuid, SettlementRecord>,
        ecs: &mut AurexWorld,
    ) -> EngineResult<Vec<EntityUuid>> {
        let mut promoted = Vec::new();
        let settlement_chunk = settlements.get(&raid.target_settlement).map(|s| {
            ChunkCoord::from_world_pos(
                s.center[0],
                s.center[2],
                ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
            )
        });

        let mut participant_ids: Vec<EntityUuid> = raid
            .attacker_ids
            .iter()
            .chain(raid.defender_ids.iter())
            .copied()
            .collect();
        participant_ids.sort();
        participant_ids.dedup();

        let chunk_matches = settlement_chunk == Some(chunk)
            || participant_ids.iter().any(|id| {
                npcs.get(id).is_some_and(|n| {
                    ChunkCoord::from_world_pos(
                        n.position[0],
                        n.position[2],
                        ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
                    ) == chunk
                })
            });

        if !chunk_matches {
            return Ok(promoted);
        }

        for id in participant_ids {
            let Some(npc) = npcs.get_mut(&id) else {
                continue;
            };
            if !npc.alive {
                continue;
            }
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
            }
            promoted.push(npc.id);
        }

        raid.promoted_to_3d = true;
        raid.active = false;
        Ok(promoted)
    }
}

/// Persistent autonomous trade caravan connecting two settlements along a regional route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TradeCaravan {
    pub caravan_id: EntityUuid,
    pub faction_id: FactionId,
    pub origin_settlement: EntityUuid,
    pub destination_settlement: EntityUuid,
    pub trader_ids: Vec<EntityUuid>,
    pub position: [f32; 3],
    pub progress: f32,
    pub inventory: BTreeMap<String, u32>,
    pub alive: bool,
}

impl TradeCaravan {
    #[must_use]
    pub fn new(
        caravan_id: EntityUuid,
        faction_id: FactionId,
        origin_settlement: EntityUuid,
        destination_settlement: EntityUuid,
        trader_ids: Vec<EntityUuid>,
        position: [f32; 3],
        inventory: BTreeMap<String, u32>,
    ) -> Self {
        Self {
            caravan_id,
            faction_id,
            origin_settlement,
            destination_settlement,
            trader_ids,
            position,
            progress: 0.0,
            inventory,
            alive: true,
        }
    }
}

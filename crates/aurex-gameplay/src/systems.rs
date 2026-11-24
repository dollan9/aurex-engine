#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use aurex_core::{
    DeterministicRng, EngineError, EngineResult, EntityUuid, FactionId, StructuralPartId,
};
use aurex_ecs::{EngineEvent, EventBus, PropertyValue};
use serde::{Deserialize, Serialize};

// ============================================================================
// 1. Inventory
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemStack {
    pub item_id: String,
    pub quantity: u32,
    pub unit_weight: f32,
    pub max_stack: u32,
    pub durability: Option<f32>,
    pub metadata: BTreeMap<String, String>,
}

impl ItemStack {
    #[must_use]
    pub fn new(item_id: impl Into<String>, quantity: u32, unit_weight: f32) -> Self {
        Self {
            item_id: item_id.into(),
            quantity,
            unit_weight: unit_weight.max(0.0),
            max_stack: 99,
            durability: None,
            metadata: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with_max_stack(mut self, max_stack: u32) -> Self {
        self.max_stack = max_stack.max(1);
        self
    }

    #[must_use]
    pub fn total_weight(&self) -> f32 {
        self.unit_weight * (self.quantity as f32)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InventoryComponent {
    pub slots: Vec<Option<ItemStack>>,
    pub max_slots: usize,
    pub weight_limit: f32,
}

impl InventoryComponent {
    #[must_use]
    pub fn new(max_slots: usize, weight_limit: f32) -> Self {
        Self {
            slots: vec![None; max_slots],
            max_slots,
            weight_limit: weight_limit.max(0.0),
        }
    }

    #[must_use]
    pub fn current_weight(&self) -> f32 {
        self.slots
            .iter()
            .flatten()
            .map(ItemStack::total_weight)
            .sum()
    }

    #[must_use]
    pub fn count_item(&self, item_id: &str) -> u32 {
        self.slots
            .iter()
            .flatten()
            .filter(|stack| stack.item_id == item_id)
            .map(|stack| stack.quantity)
            .sum()
    }

    pub fn add_item(&mut self, item: ItemStack) -> EngineResult<()> {
        if item.quantity == 0 {
            return Err(EngineError::invalid_input(
                "Cannot add zero quantity item stack",
            ));
        }
        if item.max_stack == 0 {
            return Err(EngineError::invalid_input("Item max_stack must be >= 1"));
        }
        let added_weight = item.total_weight();
        if self.current_weight() + added_weight > self.weight_limit + 0.0001 {
            return Err(EngineError::validation(format!(
                "Adding '{}' exceeds inventory weight limit ({:.2} kg)",
                item.item_id, self.weight_limit
            )));
        }

        // Simulate placement first so add_item is atomic on slot exhaustion.
        let mut simulated = self.slots.clone();
        let mut remaining = item.quantity;

        for stack in simulated.iter_mut().flatten() {
            if stack.item_id == item.item_id
                && stack.durability == item.durability
                && stack.metadata == item.metadata
                && stack.quantity < stack.max_stack
            {
                let space = stack.max_stack - stack.quantity;
                let put = remaining.min(space);
                stack.quantity += put;
                remaining -= put;
                if remaining == 0 {
                    break;
                }
            }
        }

        if remaining > 0 {
            for slot in &mut simulated {
                if slot.is_none() {
                    let put = remaining.min(item.max_stack);
                    let mut new_stack = item.clone();
                    new_stack.quantity = put;
                    *slot = Some(new_stack);
                    remaining -= put;
                    if remaining == 0 {
                        break;
                    }
                }
            }
        }

        if remaining > 0 {
            return Err(EngineError::validation(format!(
                "Insufficient inventory slots for '{}'",
                item.item_id
            )));
        }

        self.slots = simulated;
        Ok(())
    }

    pub fn remove_item(&mut self, item_id: &str, quantity: u32) -> EngineResult<Vec<ItemStack>> {
        if quantity == 0 {
            return Err(EngineError::invalid_input(
                "Cannot remove zero quantity from inventory",
            ));
        }
        if self.count_item(item_id) < quantity {
            return Err(EngineError::validation(format!(
                "Insufficient '{}' in inventory (needed {})",
                item_id, quantity
            )));
        }

        let mut remaining = quantity;
        let mut removed = Vec::new();
        for slot in &mut self.slots {
            if remaining == 0 {
                break;
            }
            let take_all = if let Some(stack) = slot.as_mut() {
                if stack.item_id == item_id {
                    let take = remaining.min(stack.quantity);
                    let mut extracted = stack.clone();
                    extracted.quantity = take;
                    removed.push(extracted);
                    stack.quantity -= take;
                    remaining -= take;
                    stack.quantity == 0
                } else {
                    false
                }
            } else {
                false
            };
            if take_all {
                *slot = None;
            }
        }
        Ok(removed)
    }

    pub fn transfer(
        &mut self,
        target: &mut InventoryComponent,
        item_id: &str,
        quantity: u32,
    ) -> EngineResult<()> {
        if quantity == 0 {
            return Err(EngineError::invalid_input(
                "Transfer quantity must be greater than zero",
            ));
        }
        // Snapshot both inventories for atomic transfer.
        let mut src_clone = self.clone();
        let mut dst_clone = target.clone();
        let extracted = src_clone.remove_item(item_id, quantity)?;
        for stack in extracted {
            dst_clone.add_item(stack)?;
        }
        *self = src_clone;
        *target = dst_clone;
        Ok(())
    }
}

// ============================================================================
// 2. Crafting
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngredientSpec {
    pub item_id: String,
    pub quantity: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CraftingRecipe {
    pub id: String,
    pub name: String,
    pub station_tag: String,
    pub inputs: Vec<IngredientSpec>,
    pub output: ItemStack,
    pub craft_time_secs: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CraftingStation {
    pub id: String,
    pub station_tag: String,
    pub recipes: BTreeMap<String, CraftingRecipe>,
}

impl CraftingStation {
    #[must_use]
    pub fn new(id: impl Into<String>, station_tag: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            station_tag: station_tag.into(),
            recipes: BTreeMap::new(),
        }
    }

    pub fn register_recipe(&mut self, recipe: CraftingRecipe) {
        self.recipes.insert(recipe.id.clone(), recipe);
    }

    pub fn can_craft(&self, recipe_id: &str, inventory: &InventoryComponent) -> EngineResult<bool> {
        let recipe = self.recipes.get(recipe_id).ok_or_else(|| {
            EngineError::not_found(format!("Crafting recipe '{recipe_id}' not found"))
        })?;
        if recipe.station_tag != self.station_tag {
            return Ok(false);
        }
        for ing in &recipe.inputs {
            if inventory.count_item(&ing.item_id) < ing.quantity {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn craft(
        &self,
        recipe_id: &str,
        inventory: &mut InventoryComponent,
    ) -> EngineResult<ItemStack> {
        let recipe = self.recipes.get(recipe_id).ok_or_else(|| {
            EngineError::not_found(format!("Crafting recipe '{recipe_id}' not found"))
        })?;
        if recipe.station_tag != self.station_tag {
            return Err(EngineError::validation(format!(
                "Recipe '{}' requires station '{}', not '{}'",
                recipe.id, recipe.station_tag, self.station_tag
            )));
        }

        let mut working_inv = inventory.clone();
        for ing in &recipe.inputs {
            if ing.quantity > 0 {
                working_inv.remove_item(&ing.item_id, ing.quantity)?;
            }
        }
        working_inv.add_item(recipe.output.clone())?;
        *inventory = working_inv;
        Ok(recipe.output.clone())
    }
}

// ============================================================================
// 3 & 4. Progression & SkillTrees
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionState {
    pub level: u32,
    pub xp: u64,
    pub xp_to_next: u64,
    pub total_xp: u64,
    pub skill_points: u32,
    pub xp_growth_factor: f32,
}

impl Default for ProgressionState {
    fn default() -> Self {
        Self::new(100, 1.25)
    }
}

impl ProgressionState {
    #[must_use]
    pub fn new(initial_xp_to_next: u64, xp_growth_factor: f32) -> Self {
        Self {
            level: 1,
            xp: 0,
            xp_to_next: initial_xp_to_next.max(1),
            total_xp: 0,
            skill_points: 0,
            xp_growth_factor: xp_growth_factor.max(1.0),
        }
    }

    /// Grants XP, leveling up as needed and awarding 1 skill point per level gained.
    pub fn grant_xp(&mut self, amount: u64) -> u32 {
        self.xp = self.xp.saturating_add(amount);
        self.total_xp = self.total_xp.saturating_add(amount);
        let mut levels_gained = 0u32;
        while self.xp >= self.xp_to_next {
            self.xp -= self.xp_to_next;
            self.level = self.level.saturating_add(1);
            self.skill_points = self.skill_points.saturating_add(1);
            levels_gained = levels_gained.saturating_add(1);
            let next = ((self.xp_to_next as f64) * f64::from(self.xp_growth_factor)).round() as u64;
            self.xp_to_next = next.max(self.xp_to_next + 1);
        }
        levels_gained
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillNodeSpec {
    pub id: String,
    pub name: String,
    pub cost: u32,
    pub max_rank: u32,
    pub prerequisites: Vec<String>,
    pub modifiers: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillTree {
    pub id: String,
    pub nodes: BTreeMap<String, SkillNodeSpec>,
    pub unlocked_ranks: BTreeMap<String, u32>,
}

impl SkillTree {
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            nodes: BTreeMap::new(),
            unlocked_ranks: BTreeMap::new(),
        }
    }

    pub fn add_node(&mut self, node: SkillNodeSpec) {
        self.nodes.insert(node.id.clone(), node);
    }

    #[must_use]
    pub fn rank_of(&self, node_id: &str) -> u32 {
        self.unlocked_ranks.get(node_id).copied().unwrap_or(0)
    }

    pub fn unlock_skill(
        &mut self,
        node_id: &str,
        progression: &mut ProgressionState,
    ) -> EngineResult<u32> {
        let node = self
            .nodes
            .get(node_id)
            .ok_or_else(|| EngineError::not_found(format!("Skill node '{node_id}' not found")))?;
        let current_rank = self.rank_of(node_id);
        if current_rank >= node.max_rank {
            return Err(EngineError::validation(format!(
                "Skill '{node_id}' is already at max rank {}",
                node.max_rank
            )));
        }
        for prereq in &node.prerequisites {
            if self.rank_of(prereq) == 0 {
                return Err(EngineError::validation(format!(
                    "Skill '{node_id}' requires prerequisite '{prereq}'"
                )));
            }
        }
        if progression.skill_points < node.cost {
            return Err(EngineError::validation(format!(
                "Insufficient skill points for '{node_id}': need {}, have {}",
                node.cost, progression.skill_points
            )));
        }
        progression.skill_points -= node.cost;
        let next_rank = current_rank + 1;
        self.unlocked_ranks.insert(node_id.to_string(), next_rank);
        Ok(next_rank)
    }

    #[must_use]
    pub fn total_modifier(&self, modifier_key: &str) -> f32 {
        let mut total = 0.0f32;
        for (node_id, &rank) in &self.unlocked_ranks {
            if rank > 0
                && let Some(node) = self.nodes.get(node_id)
                && let Some(&val) = node.modifiers.get(modifier_key)
            {
                total += val * (rank as f32);
            }
        }
        total
    }
}

// ============================================================================
// 5 & 6. Combat & Weapons
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DamageType {
    Physical,
    Thermal,
    Chemical,
    Electrical,
    Explosive,
    Custom(String),
}

impl DamageType {
    #[must_use]
    pub fn key(&self) -> &str {
        match self {
            Self::Physical => "physical",
            Self::Thermal => "thermal",
            Self::Chemical => "chemical",
            Self::Electrical => "electrical",
            Self::Explosive => "explosive",
            Self::Custom(name) => name.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeaponSpec {
    pub id: String,
    pub name: String,
    pub base_damage: f32,
    pub damage_type: DamageType,
    pub range: f32,
    pub fire_rate_rps: f32,
    pub magazine_size: u32,
    pub ammo_in_mag: u32,
    pub armor_penetration: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombatTarget {
    pub entity: EntityUuid,
    pub health: f32,
    pub max_health: f32,
    pub armor: f32,
    pub resistances: BTreeMap<String, f32>,
    pub alive: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DamageReport {
    pub target: EntityUuid,
    pub raw_damage: f32,
    pub mitigated_damage: f32,
    pub remaining_health: f32,
    pub defeated: bool,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct CombatResolver;

impl CombatResolver {
    pub fn fire_weapon(
        weapon: &mut WeaponSpec,
        target: &mut CombatTarget,
        distance: f32,
        hit_multiplier: f32,
    ) -> EngineResult<DamageReport> {
        if weapon.ammo_in_mag == 0 {
            return Err(EngineError::validation(format!(
                "Weapon '{}' magazine is empty",
                weapon.name
            )));
        }
        if !distance.is_finite() || distance < 0.0 {
            return Err(EngineError::invalid_input("Distance must be non-negative"));
        }
        if distance > weapon.range {
            return Err(EngineError::validation(format!(
                "Target out of weapon '{}' range ({:.1}m > {:.1}m)",
                weapon.name, distance, weapon.range
            )));
        }
        weapon.ammo_in_mag -= 1;
        let raw = (weapon.base_damage * hit_multiplier.max(0.0)).max(0.0);
        Self::apply_damage(target, raw, &weapon.damage_type, weapon.armor_penetration)
    }

    pub fn apply_damage(
        target: &mut CombatTarget,
        amount: f32,
        damage_type: &DamageType,
        armor_penetration: f32,
    ) -> EngineResult<DamageReport> {
        if !amount.is_finite() || amount < 0.0 {
            return Err(EngineError::invalid_input(
                "Damage amount must be finite and non-negative",
            ));
        }
        let effective_armor = (target.armor * (1.0 - armor_penetration.clamp(0.0, 1.0))).max(0.0);
        let armor_factor = 100.0 / (100.0 + effective_armor);
        let resist = target
            .resistances
            .get(damage_type.key())
            .copied()
            .unwrap_or(0.0)
            .clamp(-1.0, 0.95);
        let mitigated = (amount * armor_factor * (1.0 - resist)).max(0.0);
        target.health = (target.health - mitigated).max(0.0);
        if target.health <= 0.0 {
            target.alive = false;
        }
        Ok(DamageReport {
            target: target.entity,
            raw_damage: amount,
            mitigated_damage: mitigated,
            remaining_health: target.health,
            defeated: !target.alive,
        })
    }
}

// ============================================================================
// 7 & 8. Building & Destruction
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildingBlueprint {
    pub id: String,
    pub name: String,
    pub category: String,
    pub size: [f32; 3],
    pub max_health: f32,
    pub cost: Vec<IngredientSpec>,
    pub snaps_to_grid: bool,
    pub grid_size: f32,
    pub part_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedBuilding {
    pub id: EntityUuid,
    pub blueprint_id: String,
    pub position: [f32; 3],
    pub rotation_deg: f32,
    pub health: f32,
    pub max_health: f32,
    pub parts: BTreeMap<StructuralPartId, f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DestructionEvent {
    pub target_entity: EntityUuid,
    pub part_id: Option<StructuralPartId>,
    pub impact_point: [f32; 3],
    pub damage: f32,
    pub destroyed_completely: bool,
    pub debris_spawns: Vec<String>,
}

pub fn place_building(
    blueprint: &BuildingBlueprint,
    position: [f32; 3],
    rotation_deg: f32,
    inventory: &mut InventoryComponent,
) -> EngineResult<PlacedBuilding> {
    let mut working_inv = inventory.clone();
    for ing in &blueprint.cost {
        if ing.quantity > 0 {
            working_inv.remove_item(&ing.item_id, ing.quantity)?;
        }
    }
    let snapped_pos = if blueprint.snaps_to_grid && blueprint.grid_size > 0.01 {
        let g = blueprint.grid_size;
        [
            (position[0] / g).round() * g,
            position[1],
            (position[2] / g).round() * g,
        ]
    } else {
        position
    };
    let building_id = EntityUuid::new();
    let mut parts = BTreeMap::new();
    let part_health = (blueprint.max_health / (blueprint.part_tags.len().max(1) as f32)).max(1.0);
    if blueprint.part_tags.is_empty() {
        let pid = StructuralPartId::from_building_and_slot(building_id, 0, "core");
        parts.insert(pid, blueprint.max_health.max(1.0));
    } else {
        for (idx, tag) in blueprint.part_tags.iter().enumerate() {
            let pid = StructuralPartId::from_building_and_slot(building_id, idx as u32, tag);
            parts.insert(pid, part_health);
        }
    }
    *inventory = working_inv;
    Ok(PlacedBuilding {
        id: building_id,
        blueprint_id: blueprint.id.clone(),
        position: snapped_pos,
        rotation_deg,
        health: blueprint.max_health,
        max_health: blueprint.max_health,
        parts,
    })
}

pub fn apply_structural_damage(
    building: &mut PlacedBuilding,
    part_id: Option<StructuralPartId>,
    damage: f32,
    impact_point: [f32; 3],
) -> EngineResult<DestructionEvent> {
    if !damage.is_finite() || damage < 0.0 {
        return Err(EngineError::invalid_input(
            "Structural damage must be finite and non-negative",
        ));
    }
    let mut debris_spawns = Vec::new();
    if let Some(pid) = part_id
        && let Some(part_hp) = building.parts.get_mut(&pid)
    {
        *part_hp = (*part_hp - damage).max(0.0);
        if *part_hp <= 0.0 {
            debris_spawns.push(format!("debris_{}", building.blueprint_id));
        }
    }
    building.health = (building.health - damage).max(0.0);
    let destroyed_completely = building.health <= 0.0;
    if destroyed_completely && debris_spawns.is_empty() {
        debris_spawns.push(format!("rubble_{}", building.blueprint_id));
    }
    Ok(DestructionEvent {
        target_entity: building.id,
        part_id,
        impact_point,
        damage,
        destroyed_completely,
        debris_spawns,
    })
}

/// Publishes a `DestructionEvent` onto the ECS `EventBus` for blueprints, scripts, and audio/VFX listeners.
pub fn emit_destruction_event(bus: &mut EventBus, event: &DestructionEvent, sim_tick: u64) {
    let mut payload = BTreeMap::new();
    payload.insert(
        "damage".to_string(),
        PropertyValue::Float(f64::from(event.damage)),
    );
    payload.insert(
        "destroyed_completely".to_string(),
        PropertyValue::Bool(event.destroyed_completely),
    );
    payload.insert(
        "impact_point".to_string(),
        PropertyValue::Vec3(event.impact_point),
    );
    bus.emit(EngineEvent {
        event_name: "gameplay.destruction".to_string(),
        source_entity: None,
        target_entity: Some(event.target_entity),
        payload,
        sim_tick,
    });
}

// ============================================================================
// 9. Vehicles
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VehicleState {
    pub id: EntityUuid,
    pub model_id: String,
    pub speed_mps: f32,
    pub max_speed_mps: f32,
    pub fuel: f32,
    pub max_fuel: f32,
    pub fuel_burn_per_sec: f32,
    pub health: f32,
    pub max_health: f32,
    pub driver: Option<EntityUuid>,
    pub passengers: Vec<EntityUuid>,
    pub seat_capacity: usize,
}

impl VehicleState {
    pub fn mount(&mut self, occupant: EntityUuid) -> EngineResult<()> {
        if self.driver == Some(occupant) || self.passengers.contains(&occupant) {
            return Err(EngineError::already_exists(
                "Occupant is already mounted in vehicle",
            ));
        }
        let occupied = usize::from(self.driver.is_some()) + self.passengers.len();
        if occupied >= self.seat_capacity {
            return Err(EngineError::validation("Vehicle has no free seats"));
        }
        if self.driver.is_none() {
            self.driver = Some(occupant);
        } else {
            self.passengers.push(occupant);
        }
        Ok(())
    }

    pub fn dismount(&mut self, occupant: EntityUuid) -> EngineResult<()> {
        if self.driver == Some(occupant) {
            self.driver = None;
            return Ok(());
        }
        if let Some(pos) = self.passengers.iter().position(|p| *p == occupant) {
            self.passengers.remove(pos);
            return Ok(());
        }
        Err(EngineError::not_found(
            "Occupant is not inside this vehicle",
        ))
    }

    pub fn step(&mut self, throttle: f32, dt_secs: f32) -> EngineResult<f32> {
        if !dt_secs.is_finite() || dt_secs < 0.0 {
            return Err(EngineError::invalid_input("dt_secs must be non-negative"));
        }
        if self.driver.is_none() || self.fuel <= 0.0 || self.health <= 0.0 {
            self.speed_mps = (self.speed_mps * (1.0 - (dt_secs * 2.0).clamp(0.0, 1.0))).max(0.0);
            return Ok(self.speed_mps * dt_secs);
        }
        let clamped_throttle = throttle.clamp(-1.0, 1.0);
        let burn = self.fuel_burn_per_sec * clamped_throttle.abs() * dt_secs;
        self.fuel = (self.fuel - burn).max(0.0);
        self.speed_mps = (clamped_throttle * self.max_speed_mps)
            .clamp(-self.max_speed_mps * 0.5, self.max_speed_mps);
        Ok(self.speed_mps * dt_secs)
    }
}

// ============================================================================
// 10. Interaction
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Interactable {
    pub id: EntityUuid,
    pub prompt_key: String,
    pub range: f32,
    pub cooldown_secs: f32,
    pub cooldown_remaining: f32,
    pub single_use: bool,
    pub used: bool,
    pub action_tag: String,
}

impl Interactable {
    pub fn tick_cooldown(&mut self, dt_secs: f32) {
        if dt_secs > 0.0 {
            self.cooldown_remaining = (self.cooldown_remaining - dt_secs).max(0.0);
        }
    }

    pub fn interact(&mut self, actor_distance: f32) -> EngineResult<String> {
        if actor_distance > self.range {
            return Err(EngineError::validation("Actor is out of interaction range"));
        }
        if self.single_use && self.used {
            return Err(EngineError::validation(
                "Interactable has already been consumed",
            ));
        }
        if self.cooldown_remaining > 0.0 {
            return Err(EngineError::validation("Interactable is on cooldown"));
        }
        self.used = true;
        self.cooldown_remaining = self.cooldown_secs;
        Ok(self.action_tag.clone())
    }
}

// ============================================================================
// 11. Quests
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum QuestStatus {
    Active,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestObjective {
    pub id: String,
    pub description: String,
    pub required_count: u32,
    pub current_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestEntry {
    pub id: String,
    pub title: String,
    pub status: QuestStatus,
    pub objectives: Vec<QuestObjective>,
    pub reward_xp: u64,
    pub reward_items: Vec<ItemStack>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QuestLog {
    pub quests: BTreeMap<String, QuestEntry>,
}

impl QuestLog {
    pub fn accept_quest(&mut self, quest: QuestEntry) -> EngineResult<()> {
        if self.quests.contains_key(&quest.id) {
            return Err(EngineError::already_exists(format!(
                "Quest '{}' is already in quest log",
                quest.id
            )));
        }
        self.quests.insert(quest.id.clone(), quest);
        Ok(())
    }

    pub fn advance_objective(
        &mut self,
        quest_id: &str,
        objective_id: &str,
        delta: u32,
    ) -> EngineResult<bool> {
        let quest = self
            .quests
            .get_mut(quest_id)
            .ok_or_else(|| EngineError::not_found(format!("Quest '{quest_id}' not found")))?;
        if quest.status != QuestStatus::Active {
            return Err(EngineError::validation(format!(
                "Quest '{quest_id}' is not active"
            )));
        }
        let obj = quest
            .objectives
            .iter_mut()
            .find(|o| o.id == objective_id)
            .ok_or_else(|| {
                EngineError::not_found(format!("Objective '{objective_id}' not found"))
            })?;
        obj.current_count = obj
            .current_count
            .saturating_add(delta)
            .min(obj.required_count);
        let all_done = quest
            .objectives
            .iter()
            .all(|o| o.current_count >= o.required_count);
        if all_done {
            quest.status = QuestStatus::Completed;
        }
        Ok(all_done)
    }
}

// ============================================================================
// 12. Dialogue
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueChoice {
    pub text_key: String,
    pub next_node: Option<String>,
    pub required_flag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueNode {
    pub id: String,
    pub speaker_key: String,
    pub line_key: String,
    pub choices: Vec<DialogueChoice>,
    pub set_flag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueGraph {
    pub id: String,
    pub start_node: String,
    pub nodes: BTreeMap<String, DialogueNode>,
}

impl DialogueGraph {
    pub fn advance(
        &self,
        current_node_id: &str,
        choice_index: usize,
        flags: &mut BTreeSet<String>,
    ) -> EngineResult<Option<String>> {
        let node = self.nodes.get(current_node_id).ok_or_else(|| {
            EngineError::not_found(format!("Dialogue node '{current_node_id}' not found"))
        })?;
        if let Some(flag) = &node.set_flag {
            flags.insert(flag.clone());
        }
        let choice = node.choices.get(choice_index).ok_or_else(|| {
            EngineError::invalid_input(format!("Dialogue choice index {choice_index} invalid"))
        })?;
        if let Some(req) = &choice.required_flag
            && !flags.contains(req)
        {
            return Err(EngineError::permission_denied(format!(
                "Dialogue choice requires flag '{req}'"
            )));
        }
        Ok(choice.next_node.clone())
    }
}

// ============================================================================
// 13. Survival
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurvivalStats {
    pub hunger: f32,
    pub thirst: f32,
    pub stamina: f32,
    pub temperature: f32,
    pub hunger_decay_per_sec: f32,
    pub thirst_decay_per_sec: f32,
    pub stamina_regen_per_sec: f32,
}

impl Default for SurvivalStats {
    fn default() -> Self {
        Self {
            hunger: 100.0,
            thirst: 100.0,
            stamina: 100.0,
            temperature: 37.0,
            hunger_decay_per_sec: 0.05,
            thirst_decay_per_sec: 0.08,
            stamina_regen_per_sec: 12.0,
        }
    }
}

impl SurvivalStats {
    pub fn tick(&mut self, dt_secs: f32, sprinting: bool, ambient_temp_c: f32) {
        if dt_secs <= 0.0 || !dt_secs.is_finite() {
            return;
        }
        self.hunger = (self.hunger - self.hunger_decay_per_sec * dt_secs).clamp(0.0, 100.0);
        self.thirst = (self.thirst - self.thirst_decay_per_sec * dt_secs).clamp(0.0, 100.0);
        if sprinting {
            self.stamina = (self.stamina - 18.0 * dt_secs).clamp(0.0, 100.0);
        } else {
            self.stamina = (self.stamina + self.stamina_regen_per_sec * dt_secs).clamp(0.0, 100.0);
        }
        let target_body_temp = 37.0 + (ambient_temp_c - 20.0) * 0.08;
        let alpha = (dt_secs * 0.1).clamp(0.0, 1.0);
        self.temperature += (target_body_temp - self.temperature) * alpha;
    }

    pub fn consume(&mut self, food: f32, water: f32) {
        self.hunger = (self.hunger + food.max(0.0)).clamp(0.0, 100.0);
        self.thirst = (self.thirst + water.max(0.0)).clamp(0.0, 100.0);
    }
}

// ============================================================================
// 14. StatusEffects
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusEffect {
    pub id: String,
    pub name: String,
    pub remaining_secs: f32,
    pub stacks: u32,
    pub max_stacks: u32,
    pub stat_deltas: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StatusEffectSet {
    pub active: BTreeMap<String, StatusEffect>,
}

impl StatusEffectSet {
    pub fn apply(&mut self, effect: StatusEffect) {
        if let Some(existing) = self.active.get_mut(&effect.id) {
            existing.stacks = existing
                .stacks
                .saturating_add(effect.stacks.max(1))
                .min(existing.max_stacks.max(1));
            existing.remaining_secs = existing.remaining_secs.max(effect.remaining_secs);
        } else {
            self.active.insert(effect.id.clone(), effect);
        }
    }

    pub fn tick(&mut self, dt_secs: f32) -> Vec<String> {
        let mut expired = Vec::new();
        for (id, eff) in &mut self.active {
            eff.remaining_secs -= dt_secs.max(0.0);
            if eff.remaining_secs <= 0.0 {
                expired.push(id.clone());
            }
        }
        for id in &expired {
            self.active.remove(id);
        }
        expired
    }

    #[must_use]
    pub fn total_modifier(&self, stat_key: &str) -> f32 {
        self.active
            .values()
            .filter_map(|eff| {
                eff.stat_deltas
                    .get(stat_key)
                    .map(|delta| delta * (eff.stacks as f32))
            })
            .sum()
    }
}

// ============================================================================
// 15. Economy
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketCommodity {
    pub item_id: String,
    pub base_price: f32,
    pub stock: u32,
    pub target_stock: u32,
    pub elasticity: f32,
    pub min_price: f32,
    pub max_price: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EconomyMarket {
    pub id: String,
    pub commodities: BTreeMap<String, MarketCommodity>,
    pub tax_rate: f32,
}

impl EconomyMarket {
    #[must_use]
    pub fn new(id: impl Into<String>, tax_rate: f32) -> Self {
        Self {
            id: id.into(),
            commodities: BTreeMap::new(),
            tax_rate: tax_rate.clamp(0.0, 0.5),
        }
    }

    pub fn register_commodity(&mut self, commodity: MarketCommodity) {
        self.commodities
            .insert(commodity.item_id.clone(), commodity);
    }

    /// Computes dynamic supply/demand price: scarcity increases price, surplus decreases price.
    pub fn current_price(&self, item_id: &str) -> EngineResult<f32> {
        let item = self.commodities.get(item_id).ok_or_else(|| {
            EngineError::not_found(format!("Market commodity '{item_id}' not found"))
        })?;
        let target = item.target_stock.max(1) as f32;
        let imbalance = (target - item.stock as f32) / target;
        let multiplier = (1.0 + imbalance * item.elasticity).max(0.1);
        let raw = item.base_price * multiplier;
        Ok(raw.clamp(item.min_price, item.max_price))
    }

    pub fn buy(&mut self, item_id: &str, quantity: u32) -> EngineResult<f32> {
        if quantity == 0 {
            return Err(EngineError::invalid_input("Buy quantity must be > 0"));
        }
        let available = self
            .commodities
            .get(item_id)
            .ok_or_else(|| EngineError::not_found(format!("Commodity '{item_id}' not found")))?
            .stock;
        if available < quantity {
            return Err(EngineError::validation(format!(
                "Market out of stock for '{item_id}' (have {available}, need {quantity})"
            )));
        }
        let mut total_cost = 0.0f32;
        for _ in 0..quantity {
            let unit_price = self.current_price(item_id)?;
            total_cost += unit_price * (1.0 + self.tax_rate);
            if let Some(c) = self.commodities.get_mut(item_id) {
                c.stock = c.stock.saturating_sub(1);
            }
        }
        Ok(total_cost)
    }

    pub fn sell(&mut self, item_id: &str, quantity: u32) -> EngineResult<f32> {
        if quantity == 0 {
            return Err(EngineError::invalid_input("Sell quantity must be > 0"));
        }
        if !self.commodities.contains_key(item_id) {
            return Err(EngineError::not_found(format!(
                "Commodity '{item_id}' not traded here"
            )));
        }
        let mut total_payout = 0.0f32;
        for _ in 0..quantity {
            let unit_price = self.current_price(item_id)?;
            total_payout += unit_price * (1.0 - self.tax_rate);
            if let Some(c) = self.commodities.get_mut(item_id) {
                c.stock = c.stock.saturating_add(1);
            }
        }
        Ok(total_payout)
    }
}

// ============================================================================
// 16. Loot
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LootEntry {
    pub item_id: String,
    pub weight: u32,
    pub min_qty: u32,
    pub max_qty: u32,
    pub unit_weight: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LootTable {
    pub id: String,
    pub entries: Vec<LootEntry>,
    pub rolls_min: u32,
    pub rolls_max: u32,
}

impl LootTable {
    pub fn roll(&self, rng: &mut DeterministicRng) -> EngineResult<Vec<ItemStack>> {
        if self.entries.is_empty() {
            return Ok(Vec::new());
        }
        let total_weight: u64 = self.entries.iter().map(|e| u64::from(e.weight)).sum();
        if total_weight == 0 {
            return Err(EngineError::validation(
                "LootTable total entry weight must exceed zero",
            ));
        }
        let min_r = self.rolls_min.min(self.rolls_max);
        let max_r = self.rolls_max.max(self.rolls_min);
        let roll_count = min_r + rng.range_u64(u64::from(max_r - min_r) + 1) as u32;

        let mut results = Vec::with_capacity(roll_count as usize);
        for _ in 0..roll_count {
            let pick = rng.range_u64(total_weight);
            let mut acc = 0u64;
            for entry in &self.entries {
                acc += u64::from(entry.weight);
                if pick < acc {
                    let min_q = entry.min_qty.min(entry.max_qty).max(1);
                    let max_q = entry.max_qty.max(min_q);
                    let qty = min_q + rng.range_u64(u64::from(max_q - min_q) + 1) as u32;
                    results.push(ItemStack::new(
                        entry.item_id.clone(),
                        qty,
                        entry.unit_weight,
                    ));
                    break;
                }
            }
        }
        Ok(results)
    }
}

// ============================================================================
// 17. Farming
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CropStage {
    Empty,
    Seeded,
    Sprout,
    Growing,
    Mature,
    Withered,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CropPlot {
    pub id: EntityUuid,
    pub crop_id: Option<String>,
    pub stage: CropStage,
    pub growth_progress: f32,
    pub growth_duration_secs: f32,
    pub hydration: f32,
    pub yield_item_id: String,
    pub yield_qty: u32,
}

impl CropPlot {
    #[must_use]
    pub fn new(id: EntityUuid) -> Self {
        Self {
            id,
            crop_id: None,
            stage: CropStage::Empty,
            growth_progress: 0.0,
            growth_duration_secs: 60.0,
            hydration: 0.5,
            yield_item_id: String::new(),
            yield_qty: 0,
        }
    }

    pub fn plant(
        &mut self,
        crop_id: impl Into<String>,
        yield_item_id: impl Into<String>,
        yield_qty: u32,
        growth_duration_secs: f32,
    ) -> EngineResult<()> {
        if !matches!(self.stage, CropStage::Empty | CropStage::Withered) {
            return Err(EngineError::validation("CropPlot already contains a crop"));
        }
        self.crop_id = Some(crop_id.into());
        self.yield_item_id = yield_item_id.into();
        self.yield_qty = yield_qty.max(1);
        self.growth_duration_secs = growth_duration_secs.max(1.0);
        self.growth_progress = 0.0;
        self.stage = CropStage::Seeded;
        Ok(())
    }

    pub fn water(&mut self, amount: f32) {
        self.hydration = (self.hydration + amount.max(0.0)).clamp(0.0, 1.0);
    }

    pub fn tick(&mut self, dt_secs: f32) {
        if dt_secs <= 0.0
            || matches!(
                self.stage,
                CropStage::Empty | CropStage::Mature | CropStage::Withered
            )
        {
            return;
        }
        self.hydration = (self.hydration - 0.005 * dt_secs).clamp(0.0, 1.0);
        if self.hydration <= 0.01 {
            self.stage = CropStage::Withered;
            return;
        }
        let rate = 0.5 + self.hydration * 0.5;
        self.growth_progress =
            (self.growth_progress + (dt_secs * rate) / self.growth_duration_secs).clamp(0.0, 1.0);
        self.stage = if self.growth_progress >= 1.0 {
            CropStage::Mature
        } else if self.growth_progress >= 0.6 {
            CropStage::Growing
        } else if self.growth_progress >= 0.25 {
            CropStage::Sprout
        } else {
            CropStage::Seeded
        };
    }

    pub fn harvest(&mut self) -> EngineResult<ItemStack> {
        if self.stage != CropStage::Mature {
            return Err(EngineError::validation("Crop is not mature for harvest"));
        }
        let item = ItemStack::new(self.yield_item_id.clone(), self.yield_qty, 0.2);
        self.crop_id = None;
        self.stage = CropStage::Empty;
        self.growth_progress = 0.0;
        Ok(item)
    }
}

// ============================================================================
// 18. Reputation
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReputationStanding {
    Hostile,
    Unfriendly,
    Neutral,
    Friendly,
    Allied,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReputationLedger {
    pub scores: BTreeMap<(EntityUuid, FactionId), i32>,
}

impl ReputationLedger {
    pub fn adjust(&mut self, actor: EntityUuid, faction: FactionId, delta: i32) -> i32 {
        let entry = self.scores.entry((actor, faction)).or_insert(0);
        *entry = entry.saturating_add(delta).clamp(-1000, 1000);
        *entry
    }

    #[must_use]
    pub fn score(&self, actor: EntityUuid, faction: FactionId) -> i32 {
        self.scores.get(&(actor, faction)).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn standing(&self, actor: EntityUuid, faction: FactionId) -> ReputationStanding {
        match self.score(actor, faction) {
            s if s <= -500 => ReputationStanding::Hostile,
            s if s <= -100 => ReputationStanding::Unfriendly,
            s if s < 100 => ReputationStanding::Neutral,
            s if s < 500 => ReputationStanding::Friendly,
            _ => ReputationStanding::Allied,
        }
    }
}

// ============================================================================
// 19. Electricity
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PowerNodeKind {
    Generator { output_watts: f32 },
    Consumer { draw_watts: f32 },
    Relay,
    Battery { capacity_wh: f32, stored_wh: f32 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerNode {
    pub id: EntityUuid,
    pub kind: PowerNodeKind,
    pub enabled: bool,
    pub powered: bool,
}

impl PowerNode {
    #[must_use]
    pub fn generator(id: EntityUuid, output_watts: f32) -> Self {
        Self {
            id,
            kind: PowerNodeKind::Generator {
                output_watts: output_watts.max(0.0),
            },
            enabled: true,
            powered: true,
        }
    }

    #[must_use]
    pub fn consumer(id: EntityUuid, draw_watts: f32) -> Self {
        Self {
            id,
            kind: PowerNodeKind::Consumer {
                draw_watts: draw_watts.max(0.0),
            },
            enabled: true,
            powered: false,
        }
    }

    #[must_use]
    pub fn relay(id: EntityUuid) -> Self {
        Self {
            id,
            kind: PowerNodeKind::Relay,
            enabled: true,
            powered: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerGridReport {
    pub networks_evaluated: usize,
    pub total_generation_watts: f32,
    pub total_demand_watts: f32,
    pub powered_consumers: usize,
    pub unpowered_consumers: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PowerGrid {
    pub nodes: BTreeMap<EntityUuid, PowerNode>,
    pub wires: BTreeMap<EntityUuid, BTreeSet<EntityUuid>>,
}

impl PowerGrid {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, node: PowerNode) {
        self.wires.entry(node.id).or_default();
        self.nodes.insert(node.id, node);
    }

    pub fn remove_node(&mut self, id: EntityUuid) {
        self.nodes.remove(&id);
        if let Some(neighbors) = self.wires.remove(&id) {
            for n in neighbors {
                if let Some(set) = self.wires.get_mut(&n) {
                    set.remove(&id);
                }
            }
        }
    }

    pub fn connect(&mut self, a: EntityUuid, b: EntityUuid) -> EngineResult<()> {
        if a == b {
            return Err(EngineError::invalid_input(
                "Cannot connect a power node to itself",
            ));
        }
        if !self.nodes.contains_key(&a) || !self.nodes.contains_key(&b) {
            return Err(EngineError::not_found(
                "Both power nodes must exist before connecting wire",
            ));
        }
        self.wires.entry(a).or_default().insert(b);
        self.wires.entry(b).or_default().insert(a);
        Ok(())
    }

    pub fn disconnect(&mut self, a: EntityUuid, b: EntityUuid) -> EngineResult<()> {
        if let Some(set) = self.wires.get_mut(&a) {
            set.remove(&b);
        }
        if let Some(set) = self.wires.get_mut(&b) {
            set.remove(&a);
        }
        Ok(())
    }

    /// Evaluates connected power sub-grids and updates `powered` flags across consumers and relays.
    pub fn evaluate(&mut self) -> PowerGridReport {
        for node in self.nodes.values_mut() {
            node.powered = false;
        }

        let all_ids: Vec<EntityUuid> = self.nodes.keys().copied().collect();
        let mut visited = BTreeSet::new();
        let mut networks_evaluated = 0usize;
        let mut total_generation = 0.0f32;
        let mut total_demand = 0.0f32;
        let mut powered_consumers = 0usize;
        let mut unpowered_consumers = 0usize;

        for start_id in all_ids {
            if visited.contains(&start_id) {
                continue;
            }
            let Some(start_node) = self.nodes.get(&start_id) else {
                continue;
            };
            if !start_node.enabled {
                visited.insert(start_id);
                continue;
            }

            // BFS over enabled connected nodes.
            let mut component = Vec::new();
            let mut queue = VecDeque::new();
            queue.push_back(start_id);
            visited.insert(start_id);

            while let Some(curr) = queue.pop_front() {
                component.push(curr);
                if let Some(neighbors) = self.wires.get(&curr) {
                    for &next in neighbors {
                        if !visited.contains(&next)
                            && self.nodes.get(&next).is_some_and(|n| n.enabled)
                        {
                            visited.insert(next);
                            queue.push_back(next);
                        }
                    }
                }
            }

            networks_evaluated += 1;
            let mut comp_gen = 0.0f32;
            let mut comp_demand = 0.0f32;

            for &nid in &component {
                if let Some(node) = self.nodes.get(&nid) {
                    match &node.kind {
                        PowerNodeKind::Generator { output_watts } => comp_gen += *output_watts,
                        PowerNodeKind::Consumer { draw_watts } => comp_demand += *draw_watts,
                        PowerNodeKind::Battery { stored_wh, .. } if *stored_wh > 0.0 => {
                            comp_gen += (*stored_wh).min(500.0);
                        }
                        PowerNodeKind::Relay | PowerNodeKind::Battery { .. } => {}
                    }
                }
            }

            total_generation += comp_gen;
            total_demand += comp_demand;
            let grid_has_power = comp_gen > 0.0 && comp_gen + 0.0001 >= comp_demand;

            for &nid in &component {
                if let Some(node) = self.nodes.get_mut(&nid) {
                    match &node.kind {
                        PowerNodeKind::Generator { output_watts } => {
                            node.powered = *output_watts > 0.0;
                        }
                        PowerNodeKind::Consumer { .. } => {
                            node.powered = grid_has_power;
                            if grid_has_power {
                                powered_consumers += 1;
                            } else {
                                unpowered_consumers += 1;
                            }
                        }
                        PowerNodeKind::Relay | PowerNodeKind::Battery { .. } => {
                            node.powered = comp_gen > 0.0;
                        }
                    }
                }
            }
        }

        PowerGridReport {
            networks_evaluated,
            total_generation_watts: total_generation,
            total_demand_watts: total_demand,
            powered_consumers,
            unpowered_consumers,
        }
    }
}

// ============================================================================
// 20. Resource Pools & Abilities (Mana / Stamina / Energy / Shield / Cooldowns)
// ============================================================================

/// Generic resource pool usable for mana, stamina, shield, oxygen, or sci-fi energy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourcePoolSpec {
    pub id: String,
    pub current: f32,
    pub max: f32,
    pub regen_per_sec: f32,
}

impl ResourcePoolSpec {
    #[must_use]
    pub fn new(id: impl Into<String>, current: f32, max: f32, regen_per_sec: f32) -> Self {
        let cap = max.max(0.0);
        Self {
            id: id.into(),
            current: current.clamp(0.0, cap),
            max: cap,
            regen_per_sec,
        }
    }
}

/// Multi-resource component attached to characters, vehicles, or devices.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ResourcePoolSet {
    pub pools: BTreeMap<String, ResourcePoolSpec>,
}

impl ResourcePoolSet {
    pub fn define_pool(&mut self, pool: ResourcePoolSpec) {
        self.pools.insert(pool.id.clone(), pool);
    }

    #[must_use]
    pub fn can_afford(&self, id: &str, amount: f32) -> bool {
        self.pools
            .get(id)
            .is_some_and(|p| amount >= 0.0 && p.current >= amount)
    }

    pub fn spend(&mut self, id: &str, amount: f32) -> EngineResult<f32> {
        if !amount.is_finite() || amount < 0.0 {
            return Err(EngineError::invalid_input("Spend amount must be >= 0"));
        }
        let pool = self
            .pools
            .get_mut(id)
            .ok_or_else(|| EngineError::not_found(format!("Resource pool '{id}' not found")))?;
        if pool.current < amount {
            return Err(EngineError::validation(format!(
                "Insufficient resource '{id}': have {:.2}, need {:.2}",
                pool.current, amount
            )));
        }
        pool.current = (pool.current - amount).max(0.0);
        Ok(pool.current)
    }

    pub fn restore(&mut self, id: &str, amount: f32) -> EngineResult<f32> {
        if !amount.is_finite() || amount < 0.0 {
            return Err(EngineError::invalid_input("Restore amount must be >= 0"));
        }
        let pool = self
            .pools
            .get_mut(id)
            .ok_or_else(|| EngineError::not_found(format!("Resource pool '{id}' not found")))?;
        pool.current = (pool.current + amount).min(pool.max);
        Ok(pool.current)
    }

    pub fn tick_regen(&mut self, dt_seconds: f32) {
        if !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return;
        }
        for pool in self.pools.values_mut() {
            pool.current = (pool.current + pool.regen_per_sec * dt_seconds).clamp(0.0, pool.max);
        }
    }
}

/// Data-driven ability definition usable across RPG spells, sci-fi gadgets, and combat skills.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilitySpec {
    pub id: String,
    pub name: String,
    pub resource_id: String,
    pub cost: f32,
    pub cooldown_secs: f32,
    pub power: f32,
    pub range_m: f32,
}

/// Manages registered abilities and per-entity activation cooldowns.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AbilitySystem {
    pub abilities: BTreeMap<String, AbilitySpec>,
    pub cooldown_remaining: BTreeMap<(EntityUuid, String), f32>,
}

impl AbilitySystem {
    pub fn register_ability(&mut self, spec: AbilitySpec) {
        self.abilities.insert(spec.id.clone(), spec);
    }

    #[must_use]
    pub fn remaining_cooldown(&self, caster: EntityUuid, ability_id: &str) -> f32 {
        self.cooldown_remaining
            .get(&(caster, ability_id.to_string()))
            .copied()
            .unwrap_or(0.0)
    }

    pub fn try_activate(
        &mut self,
        caster: EntityUuid,
        ability_id: &str,
        pools: &mut ResourcePoolSet,
    ) -> EngineResult<f32> {
        let spec = self
            .abilities
            .get(ability_id)
            .ok_or_else(|| EngineError::not_found(format!("Ability '{ability_id}' not found")))?
            .clone();
        let cd = self.remaining_cooldown(caster, ability_id);
        if cd > 0.0 {
            return Err(EngineError::validation(format!(
                "Ability '{ability_id}' on cooldown ({cd:.2}s remaining)"
            )));
        }
        if spec.cost > 0.0 && !spec.resource_id.is_empty() {
            pools.spend(&spec.resource_id, spec.cost)?;
        }
        if spec.cooldown_secs > 0.0 {
            self.cooldown_remaining
                .insert((caster, ability_id.to_string()), spec.cooldown_secs);
        }
        Ok(spec.power)
    }

    pub fn tick_cooldowns(&mut self, dt_seconds: f32) {
        if !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return;
        }
        for rem in self.cooldown_remaining.values_mut() {
            *rem = (*rem - dt_seconds).max(0.0);
        }
        self.cooldown_remaining.retain(|_, v| *v > 0.0);
    }
}

// ============================================================================
// 21. Spatial Zones (Portals & Dynamic Gravity Volumes)
// ============================================================================

/// Spatial teleporter volume connecting two world positions and facing yaw.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortalLink {
    pub id: String,
    pub source_pos: [f32; 3],
    pub source_radius: f32,
    pub dest_pos: [f32; 3],
    pub dest_yaw_deg: f32,
    pub bidirectional: bool,
}

/// Gravity evaluation rule inside a spatial zone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum GravityMode {
    Directional {
        vector: [f32; 3],
    },
    ZeroG,
    RadialPlanet {
        center: [f32; 3],
        surface_gravity: f32,
    },
}

/// Axis-aligned volume overriding world gravity with priority resolution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GravityZone {
    pub id: String,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub priority: i32,
    pub mode: GravityMode,
}

impl GravityZone {
    #[must_use]
    pub fn contains(&self, pos: [f32; 3]) -> bool {
        pos[0] >= self.min[0]
            && pos[0] <= self.max[0]
            && pos[1] >= self.min[1]
            && pos[1] <= self.max[1]
            && pos[2] >= self.min[2]
            && pos[2] <= self.max[2]
    }
}

/// Registry of teleporter portals and custom gravity volumes (zero-G, directional, planetary).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialZoneSystem {
    pub portals: Vec<PortalLink>,
    pub gravity_zones: Vec<GravityZone>,
    pub default_gravity: [f32; 3],
}

impl Default for SpatialZoneSystem {
    fn default() -> Self {
        Self {
            portals: Vec::new(),
            gravity_zones: Vec::new(),
            default_gravity: [0.0, -9.81, 0.0],
        }
    }
}

impl SpatialZoneSystem {
    pub fn add_portal(&mut self, portal: PortalLink) {
        self.portals.push(portal);
    }

    pub fn add_gravity_zone(&mut self, zone: GravityZone) {
        self.gravity_zones.push(zone);
    }

    #[must_use]
    pub fn evaluate_gravity_at(&self, pos: [f32; 3]) -> [f32; 3] {
        let best = self
            .gravity_zones
            .iter()
            .filter(|z| z.contains(pos))
            .max_by_key(|z| z.priority);

        let Some(zone) = best else {
            return self.default_gravity;
        };

        match zone.mode {
            GravityMode::Directional { vector } => vector,
            GravityMode::ZeroG => [0.0, 0.0, 0.0],
            GravityMode::RadialPlanet {
                center,
                surface_gravity,
            } => {
                let dx = center[0] - pos[0];
                let dy = center[1] - pos[1];
                let dz = center[2] - pos[2];
                let len = (dx * dx + dy * dy + dz * dz).sqrt();
                if len > 1e-5 {
                    [
                        dx / len * surface_gravity,
                        dy / len * surface_gravity,
                        dz / len * surface_gravity,
                    ]
                } else {
                    [0.0, 0.0, 0.0]
                }
            }
        }
    }

    #[must_use]
    pub fn try_traverse_portal(&self, pos: [f32; 3]) -> Option<([f32; 3], f32)> {
        for portal in &self.portals {
            let r_sq = portal.source_radius.max(0.1) * portal.source_radius.max(0.1);
            let d_src = dist_sq(pos, portal.source_pos);
            if d_src <= r_sq {
                return Some((portal.dest_pos, portal.dest_yaw_deg));
            }
            if portal.bidirectional && dist_sq(pos, portal.dest_pos) <= r_sq {
                return Some((portal.source_pos, portal.dest_yaw_deg + 180.0));
            }
        }
        None
    }
}

fn dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

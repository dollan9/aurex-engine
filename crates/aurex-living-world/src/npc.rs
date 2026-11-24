#![forbid(unsafe_code)]

use crate::brain::DecisionTrace;
use aurex_core::{AuthorityToken, ChunkCoord, DeterministicRng, EntityUuid, FactionId, SpeciesId};
use serde::{Deserialize, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// 11 normalized (`0.0..=1.0`) personality dimensions driving autonomous decisions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PersonalityTraits {
    pub aggression: f32,
    pub empathy: f32,
    pub courage: f32,
    pub fear: f32,
    pub trust: f32,
    pub loyalty: f32,
    pub greed: f32,
    pub curiosity: f32,
    pub intelligence: f32,
    pub independence: f32,
    pub risk_tolerance: f32,
}

impl Default for PersonalityTraits {
    fn default() -> Self {
        Self {
            aggression: 0.35,
            empathy: 0.55,
            courage: 0.50,
            fear: 0.35,
            trust: 0.50,
            loyalty: 0.60,
            greed: 0.30,
            curiosity: 0.50,
            intelligence: 0.50,
            independence: 0.45,
            risk_tolerance: 0.45,
        }
    }
}

impl PersonalityTraits {
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            aggression: self.aggression.clamp(0.0, 1.0),
            empathy: self.empathy.clamp(0.0, 1.0),
            courage: self.courage.clamp(0.0, 1.0),
            fear: self.fear.clamp(0.0, 1.0),
            trust: self.trust.clamp(0.0, 1.0),
            loyalty: self.loyalty.clamp(0.0, 1.0),
            greed: self.greed.clamp(0.0, 1.0),
            curiosity: self.curiosity.clamp(0.0, 1.0),
            intelligence: self.intelligence.clamp(0.0, 1.0),
            independence: self.independence.clamp(0.0, 1.0),
            risk_tolerance: self.risk_tolerance.clamp(0.0, 1.0),
        }
    }

    #[must_use]
    pub fn randomize(rng: &mut DeterministicRng) -> Self {
        Self {
            aggression: rng.next_f32(),
            empathy: rng.next_f32(),
            courage: rng.next_f32(),
            fear: rng.next_f32(),
            trust: rng.next_f32(),
            loyalty: rng.next_f32(),
            greed: rng.next_f32(),
            curiosity: rng.next_f32(),
            intelligence: rng.next_f32(),
            independence: rng.next_f32(),
            risk_tolerance: rng.next_f32(),
        }
        .clamped()
    }
}

/// Seven normalized (`0.0..=1.0`) survival and psychological needs.
/// Higher values (`1.0`) indicate full satisfaction/wellbeing; lower values (`0.0`)
/// indicate critical depletion (starving, dehydrated, exhausted, unsafe, isolated, dying, broken).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NpcNeeds {
    pub hunger: f32,
    pub thirst: f32,
    pub fatigue: f32,
    pub safety: f32,
    pub social: f32,
    pub health: f32,
    pub morale: f32,
}

impl Default for NpcNeeds {
    fn default() -> Self {
        Self {
            hunger: 1.0,
            thirst: 1.0,
            fatigue: 1.0,
            safety: 1.0,
            social: 0.85,
            health: 1.0,
            morale: 0.85,
        }
    }
}

impl NpcNeeds {
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            hunger: self.hunger.clamp(0.0, 1.0),
            thirst: self.thirst.clamp(0.0, 1.0),
            fatigue: self.fatigue.clamp(0.0, 1.0),
            safety: self.safety.clamp(0.0, 1.0),
            social: self.social.clamp(0.0, 1.0),
            health: self.health.clamp(0.0, 1.0),
            morale: self.morale.clamp(0.0, 1.0),
        }
    }

    /// Applies time-based depletion over `elapsed_hours` in simulation time.
    pub fn apply_decay(&mut self, elapsed_hours: f32) {
        if !elapsed_hours.is_finite() || elapsed_hours <= 0.0 {
            return;
        }
        self.hunger = (self.hunger - 0.025 * elapsed_hours).clamp(0.0, 1.0);
        self.thirst = (self.thirst - 0.04 * elapsed_hours).clamp(0.0, 1.0);
        self.fatigue = (self.fatigue - 0.03 * elapsed_hours).clamp(0.0, 1.0);
        self.social = (self.social - 0.012 * elapsed_hours).clamp(0.0, 1.0);
        if self.hunger < 0.15 || self.thirst < 0.15 {
            self.health = (self.health - 0.03 * elapsed_hours).clamp(0.0, 1.0);
            self.morale = (self.morale - 0.04 * elapsed_hours).clamp(0.0, 1.0);
        }
    }

    #[must_use]
    pub fn average_wellbeing(&self) -> f32 {
        (self.hunger
            + self.thirst
            + self.fatigue
            + self.safety
            + self.social
            + self.health
            + self.morale)
            / 7.0
    }
}

/// Individual episodic or rumor memory stored by an NPC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: u64,
    pub sim_tick: u64,
    pub event_tag: String,
    pub place_tag: Option<String>,
    pub tags: Vec<String>,
    pub location: Option<[f32; 3]>,
    pub subject: Option<EntityUuid>,
    pub faction_tag: Option<FactionId>,
    pub summary: String,
    /// Emotional impact in `[-1.0, 1.0]` (negative = threat/trauma, positive = reward/bond).
    pub emotional_weight: f32,
    /// Current recall strength in `[0.0, 1.0]`.
    pub salience: f32,
    pub is_rumor: bool,
    pub hop_count: u8,
}

/// Bounded short-term and long-term memory with forgetting curves and rumor propagation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NpcMemory {
    pub short_term: Vec<MemoryEntry>,
    pub long_term: Vec<MemoryEntry>,
    pub max_short_term: usize,
    pub max_long_term: usize,
    pub next_id: u64,
}

impl Default for NpcMemory {
    fn default() -> Self {
        Self::with_capacity(32, 128)
    }
}

impl NpcMemory {
    #[must_use]
    pub fn with_capacity(max_short_term: usize, max_long_term: usize) -> Self {
        Self {
            short_term: Vec::new(),
            long_term: Vec::new(),
            max_short_term: max_short_term.max(1),
            max_long_term: max_long_term.max(1),
            next_id: 1,
        }
    }

    /// Records a memory entry, promoting high-emotion entries into long-term memory and
    /// evicting the lowest-salience items when bounded capacity is reached.
    pub fn record(&mut self, mut entry: MemoryEntry) -> u64 {
        let assigned_id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        entry.id = assigned_id;
        entry.emotional_weight = entry.emotional_weight.clamp(-1.0, 1.0);
        entry.salience = entry.salience.clamp(0.0, 1.0);

        let promote_to_long_term = entry.emotional_weight.abs() >= 0.55 || entry.salience >= 0.85;
        if promote_to_long_term {
            Self::insert_bounded(&mut self.long_term, entry.clone(), self.max_long_term);
        }
        Self::insert_bounded(&mut self.short_term, entry, self.max_short_term);
        assigned_id
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_event(
        &mut self,
        sim_tick: u64,
        event_tag: impl Into<String>,
        place_tag: Option<String>,
        location: Option<[f32; 3]>,
        subject: Option<EntityUuid>,
        summary: impl Into<String>,
        emotional_weight: f32,
        salience: f32,
    ) -> u64 {
        let event_str = event_tag.into();
        let mut tags = vec![event_str.clone()];
        if let Some(ref place) = place_tag {
            tags.push(place.clone());
        }
        self.record(MemoryEntry {
            id: 0,
            sim_tick,
            event_tag: event_str,
            place_tag,
            tags,
            location,
            subject,
            faction_tag: None,
            summary: summary.into(),
            emotional_weight,
            salience,
            is_rumor: false,
            hop_count: 0,
        })
    }

    fn insert_bounded(buffer: &mut Vec<MemoryEntry>, entry: MemoryEntry, limit: usize) {
        if buffer.len() >= limit
            && let Some((weakest_idx, _)) = buffer
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.salience.total_cmp(&b.1.salience))
        {
            buffer.swap_remove(weakest_idx);
        }
        buffer.push(entry);
    }

    /// Applies an exponential forgetting curve over `elapsed_hours`.
    /// High emotional weight significantly slows memory decay.
    pub fn decay(&mut self, elapsed_hours: f32) {
        if !elapsed_hours.is_finite() || elapsed_hours <= 0.0 {
            return;
        }
        for entry in &mut self.short_term {
            let emotion_shield = 1.0 - 0.7 * entry.emotional_weight.abs();
            let rate = 0.08 * emotion_shield.max(0.1);
            entry.salience = (entry.salience * (-rate * elapsed_hours).exp()).clamp(0.0, 1.0);
        }
        self.short_term.retain(|e| e.salience >= 0.05);

        for entry in &mut self.long_term {
            let emotion_shield = 1.0 - 0.85 * entry.emotional_weight.abs();
            let rate = 0.008 * emotion_shield.max(0.05);
            entry.salience = (entry.salience * (-rate * elapsed_hours).exp()).clamp(0.0, 1.0);
        }
        self.long_term.retain(|e| e.salience >= 0.02);
    }

    #[must_use]
    pub fn recall_by_tag(&self, tag: &str) -> Vec<&MemoryEntry> {
        let mut seen = BTreeSet::new();
        self.short_term
            .iter()
            .chain(self.long_term.iter())
            .filter(|e| {
                (e.event_tag == tag || e.tags.iter().any(|t| t == tag)) && seen.insert(e.id)
            })
            .collect()
    }

    #[must_use]
    pub fn recall_about_entity(&self, entity: EntityUuid) -> Vec<&MemoryEntry> {
        let mut seen = BTreeSet::new();
        self.short_term
            .iter()
            .chain(self.long_term.iter())
            .filter(|e| e.subject == Some(entity) && seen.insert(e.id))
            .collect()
    }

    #[must_use]
    pub fn total_count(&self) -> usize {
        self.short_term.len() + self.long_term.len()
    }

    /// Shares salient memories as rumors with another NPC, attenuating salience and
    /// emotional weight based on `trust_factor` (`0.0..=1.0`) and hop count.
    pub fn share_rumor_with(
        &self,
        other: &mut NpcMemory,
        trust_factor: f32,
        max_rumors: usize,
    ) -> usize {
        if max_rumors == 0 {
            return 0;
        }
        let clamped_trust = trust_factor.clamp(0.0, 1.0);
        if clamped_trust <= 0.05 {
            return 0;
        }

        let mut candidates: Vec<&MemoryEntry> = self
            .short_term
            .iter()
            .chain(self.long_term.iter())
            .filter(|e| e.salience >= 0.25 && e.hop_count < 4)
            .collect();
        candidates.sort_by(|a, b| {
            b.salience
                .total_cmp(&a.salience)
                .then_with(|| b.sim_tick.cmp(&a.sim_tick))
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut shared = 0usize;
        for entry in candidates {
            if shared >= max_rumors {
                break;
            }
            let already_known = other
                .short_term
                .iter()
                .chain(other.long_term.iter())
                .any(|m| {
                    m.event_tag == entry.event_tag
                        && m.subject == entry.subject
                        && m.summary == entry.summary
                });
            if already_known {
                continue;
            }
            let mut rumor = entry.clone();
            rumor.is_rumor = true;
            rumor.hop_count = rumor.hop_count.saturating_add(1);
            rumor.salience = (rumor.salience * (0.4 + 0.45 * clamped_trust)).clamp(0.1, 1.0);
            rumor.emotional_weight *= 0.75;
            other.record(rumor);
            shared += 1;
        }
        shared
    }
}

/// Sighting record stored inside an NPC's isolated `KnowledgeSet`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnownEntityInfo {
    pub last_known_position: [f32; 3],
    pub last_seen_tick: u64,
    pub estimated_hostility: f32,
    pub is_base: bool,
}

fn serialize_sorted_uuid_set<S>(set: &HashSet<EntityUuid>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let mut sorted: Vec<EntityUuid> = set.iter().copied().collect();
    sorted.sort();
    sorted.serialize(serializer)
}

/// Strictly isolated per-NPC world knowledge. Never auto-populated with hidden player bases.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeSet {
    #[serde(serialize_with = "serialize_sorted_uuid_set")]
    pub discovered_bases: HashSet<EntityUuid>,
    pub known_locations: BTreeMap<String, [f32; 3]>,
    pub known_factions: BTreeSet<FactionId>,
    pub known_entities: BTreeMap<EntityUuid, KnownEntityInfo>,
}

impl KnowledgeSet {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_discovered_base(
        &mut self,
        base_id: EntityUuid,
        position: [f32; 3],
        sim_tick: u64,
    ) {
        self.discovered_bases.insert(base_id);
        self.record_entity_sighting(base_id, position, sim_tick, true);
    }

    #[must_use]
    pub fn knows_base(&self, base_id: EntityUuid) -> bool {
        self.discovered_bases.contains(&base_id)
    }

    pub fn record_entity_sighting(
        &mut self,
        entity_id: EntityUuid,
        position: [f32; 3],
        sim_tick: u64,
        is_base: bool,
    ) {
        self.known_entities
            .entry(entity_id)
            .and_modify(|info| {
                info.last_known_position = position;
                info.last_seen_tick = sim_tick;
                info.is_base |= is_base;
            })
            .or_insert(KnownEntityInfo {
                last_known_position: position,
                last_seen_tick: sim_tick,
                estimated_hostility: 0.0,
                is_base,
            });
    }

    pub fn record_location(&mut self, label: impl Into<String>, position: [f32; 3]) {
        self.known_locations.insert(label.into(), position);
    }

    pub fn record_faction(&mut self, faction_id: FactionId) {
        self.known_factions.insert(faction_id);
    }

    /// Deterministically shares discovered bases, locations, and factions with another NPC.
    pub fn share_knowledge_with(&self, other: &mut KnowledgeSet, sim_tick: u64) -> usize {
        let mut newly_shared = 0usize;
        let mut bases: Vec<EntityUuid> = self.discovered_bases.iter().copied().collect();
        bases.sort();
        for base_id in bases {
            if other.discovered_bases.insert(base_id) {
                newly_shared += 1;
                if let Some(info) = self.known_entities.get(&base_id) {
                    other.record_entity_sighting(base_id, info.last_known_position, sim_tick, true);
                }
            }
        }
        for (name, pos) in &self.known_locations {
            if !other.known_locations.contains_key(name) {
                other.known_locations.insert(name.clone(), *pos);
                newly_shared += 1;
            }
        }
        for &faction_id in &self.known_factions {
            if other.known_factions.insert(faction_id) {
                newly_shared += 1;
            }
        }
        newly_shared
    }
}

/// Multi-dimensional interpersonal relationship record toward another entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelationshipRecord {
    pub friendship: f32,
    pub trust: f32,
    pub loyalty: f32,
    pub fear: f32,
    pub respect: f32,
    pub hostility: f32,
    pub romance: f32,
    pub family_bond: f32,
    pub shared_memories: Vec<String>,
}

impl Default for RelationshipRecord {
    fn default() -> Self {
        Self {
            friendship: 0.25,
            trust: 0.30,
            loyalty: 0.30,
            fear: 0.0,
            respect: 0.30,
            hostility: 0.0,
            romance: 0.0,
            family_bond: 0.0,
            shared_memories: Vec::new(),
        }
    }
}

impl RelationshipRecord {
    pub fn clamp_all(&mut self) {
        self.friendship = self.friendship.clamp(0.0, 1.0);
        self.trust = self.trust.clamp(0.0, 1.0);
        self.loyalty = self.loyalty.clamp(0.0, 1.0);
        self.fear = self.fear.clamp(0.0, 1.0);
        self.respect = self.respect.clamp(0.0, 1.0);
        self.hostility = self.hostility.clamp(0.0, 1.0);
        self.romance = self.romance.clamp(0.0, 1.0);
        self.family_bond = self.family_bond.clamp(0.0, 1.0);
    }
}

/// Per-NPC relationship graph tracking bonds, hostility, and emergent betrayal risk.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RelationshipGraph {
    pub records: BTreeMap<EntityUuid, RelationshipRecord>,
}

impl RelationshipGraph {
    #[must_use]
    pub fn get(&self, target: EntityUuid) -> Option<&RelationshipRecord> {
        self.records.get(&target)
    }

    pub fn get_mut(&mut self, target: EntityUuid) -> Option<&mut RelationshipRecord> {
        self.records.get_mut(&target)
    }

    pub fn get_or_insert_default(&mut self, target: EntityUuid) -> &mut RelationshipRecord {
        self.records.entry(target).or_default()
    }

    pub fn adjust_interaction(
        &mut self,
        target: EntityUuid,
        delta_friendship: f32,
        delta_trust: f32,
        delta_hostility: f32,
        shared_memory: Option<String>,
    ) {
        let rec = self.get_or_insert_default(target);
        rec.friendship += delta_friendship;
        rec.trust += delta_trust;
        rec.hostility += delta_hostility;
        if let Some(tag) = shared_memory
            && !rec.shared_memories.contains(&tag)
        {
            if rec.shared_memories.len() >= 32 {
                rec.shared_memories.remove(0);
            }
            rec.shared_memories.push(tag);
        }
        rec.clamp_all();
    }

    /// Evaluates emergent betrayal probability (`0.0..=1.0`) toward `target` (such as a leader
    /// or ally). Increases sharply when the NPC is neglected, starved, unsafe, or demoralized,
    /// especially when paired with greed, low personal loyalty, or fractured relationship trust.
    #[must_use]
    pub fn evaluate_betrayal_risk(
        &self,
        target: EntityUuid,
        personality: &PersonalityTraits,
        needs: &NpcNeeds,
    ) -> f32 {
        let rec = self.records.get(&target).cloned().unwrap_or_default();

        let starvation_stress = (1.0 - needs.hunger).max(1.0 - needs.thirst);
        let neglect_stress = (1.0 - needs.safety) * 0.45
            + (1.0 - needs.morale) * 0.35
            + (1.0 - needs.fatigue) * 0.20;
        let deprivation = (starvation_stress * 0.6 + neglect_stress * 0.4).clamp(0.0, 1.0);

        let loyalty_anchor = (personality.loyalty * 0.45
            + rec.loyalty * 0.35
            + rec.trust * 0.20
            + rec.family_bond * 0.25)
            .clamp(0.0, 1.0);

        let temptation =
            (personality.greed * 0.45 + personality.independence * 0.25 + rec.hostility * 0.30)
                .clamp(0.0, 1.0);

        let raw_risk = deprivation * 0.65 + temptation * 0.35 - loyalty_anchor * 0.55;
        raw_risk.clamp(0.0, 1.0)
    }
}

/// Relational deed affecting trust, friendship, loyalty, and companion recruitment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustDeedKind {
    Rescued,
    Fed,
    Healed,
    GiftedItem,
    DefendedInCombat,
    Betrayed,
}

/// Complete 34-field Inspector-visible persistent NPC state record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NpcRecord {
    pub id: EntityUuid,
    pub name: String,
    pub age: u32,
    pub species: SpeciesId,
    pub appearance_seed: u64,
    pub personality: PersonalityTraits,
    pub needs: NpcNeeds,
    pub health: f32,
    pub max_health: f32,
    pub skills: BTreeMap<String, f32>,
    pub goals: Vec<String>,
    pub memory: NpcMemory,
    pub knowledge: KnowledgeSet,
    pub relationships: RelationshipGraph,
    pub inventory: BTreeMap<String, u32>,
    pub equipment: BTreeMap<String, String>,
    pub voice_profile: String,
    pub position: [f32; 3],
    pub destination: Option<[f32; 3]>,
    pub speed_mps: f32,
    pub nav_region: ChunkCoord,
    pub perception_vision_m: f32,
    pub perception_hearing_m: f32,
    pub facing_yaw_rad: f32,
    pub stealth_factor: f32,
    pub faction: Option<FactionId>,
    pub occupation: String,
    pub home_settlement: Option<EntityUuid>,
    pub group_id: Option<EntityUuid>,
    pub authority: AuthorityToken,
    pub alive: bool,
    pub brain_graph_id: String,
    pub current_activity: String,
    pub last_decision: Option<DecisionTrace>,
    #[serde(default)]
    pub recruited_companion_of: Option<EntityUuid>,
    #[serde(default)]
    pub partner: Option<EntityUuid>,
    #[serde(default)]
    pub parents: Vec<EntityUuid>,
    #[serde(default)]
    pub children: Vec<EntityUuid>,
}

impl NpcRecord {
    #[must_use]
    pub fn default_placeholder(id: EntityUuid) -> Self {
        make_npc_from_entity(
            id,
            "Placeholder",
            SpeciesId::new("human"),
            [0.0, 0.0, 0.0],
            &NpcTemplate::default(),
        )
    }
}

/// Data-driven NPC archetype template for spawning or randomizing any species/role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NpcTemplate {
    pub species: SpeciesId,
    pub occupation: String,
    pub base_health: f32,
    pub base_speed_mps: f32,
    pub vision_m: f32,
    pub hearing_m: f32,
    pub stealth_factor: f32,
    pub brain_graph_id: String,
    pub default_skills: BTreeMap<String, f32>,
    pub default_inventory: BTreeMap<String, u32>,
    pub default_equipment: BTreeMap<String, String>,
    pub default_goals: Vec<String>,
    pub personality_baseline: PersonalityTraits,
    pub age_range: (u32, u32),
    pub voice_profiles: Vec<String>,
    pub name_pool: Vec<String>,
}

impl Default for NpcTemplate {
    fn default() -> Self {
        let mut default_skills = BTreeMap::new();
        default_skills.insert("foraging".to_string(), 0.35);
        default_skills.insert("combat".to_string(), 0.30);
        let mut default_inventory = BTreeMap::new();
        default_inventory.insert("rations".to_string(), 2);
        default_inventory.insert("ammo".to_string(), 8);
        Self {
            species: SpeciesId::new("human"),
            occupation: "settler".to_string(),
            base_health: 100.0,
            base_speed_mps: 3.8,
            vision_m: 35.0,
            hearing_m: 28.0,
            stealth_factor: 0.1,
            brain_graph_id: "default_autonomous".to_string(),
            default_skills,
            default_inventory,
            default_equipment: BTreeMap::new(),
            default_goals: vec!["survive".to_string(), "gather_supplies".to_string()],
            personality_baseline: PersonalityTraits::default(),
            age_range: (20, 55),
            voice_profiles: vec![
                "calm_alto".to_string(),
                "steady_tenor".to_string(),
                "gruff_baritone".to_string(),
            ],
            name_pool: vec![
                "Rowan".to_string(),
                "Soren".to_string(),
                "Kira".to_string(),
                "Maren".to_string(),
                "Dorian".to_string(),
                "Talia".to_string(),
            ],
        }
    }
}

/// Constructs a complete `NpcRecord` bound to an existing entity UUID from a template.
#[must_use]
pub fn make_npc_from_entity(
    id: EntityUuid,
    name: impl Into<String>,
    species: SpeciesId,
    position: [f32; 3],
    template: &NpcTemplate,
) -> NpcRecord {
    let max_health = template.base_health.max(1.0);
    let voice_profile = template
        .voice_profiles
        .first()
        .cloned()
        .unwrap_or_else(|| "neutral".to_string());

    NpcRecord {
        id,
        name: name.into(),
        age: template.age_range.0.max(1),
        species,
        appearance_seed: 0,
        personality: template.personality_baseline.clamped(),
        needs: NpcNeeds::default(),
        health: max_health,
        max_health,
        skills: template.default_skills.clone(),
        goals: template.default_goals.clone(),
        memory: NpcMemory::default(),
        knowledge: KnowledgeSet::new(),
        relationships: RelationshipGraph::default(),
        inventory: template.default_inventory.clone(),
        equipment: template.default_equipment.clone(),
        voice_profile,
        position,
        destination: None,
        speed_mps: template.base_speed_mps.max(0.1),
        nav_region: ChunkCoord::from_world_pos(
            position[0],
            position[2],
            ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
        ),
        perception_vision_m: template.vision_m.max(0.0),
        perception_hearing_m: template.hearing_m.max(0.0),
        facing_yaw_rad: 0.0,
        stealth_factor: template.stealth_factor.clamp(0.0, 1.0),
        faction: None,
        occupation: template.occupation.clone(),
        home_settlement: None,
        group_id: None,
        authority: AuthorityToken::default(),
        alive: true,
        brain_graph_id: template.brain_graph_id.clone(),
        current_activity: "idle".to_string(),
        last_decision: None,
        recruited_companion_of: None,
        partner: None,
        parents: Vec::new(),
        children: Vec::new(),
    }
}

/// Deterministically generates a randomized `NpcRecord` from a template using `DeterministicRng`.
#[must_use]
pub fn randomize_npc(
    rng: &mut DeterministicRng,
    id: EntityUuid,
    position: [f32; 3],
    template: &NpcTemplate,
    faction: Option<FactionId>,
    home_settlement: Option<EntityUuid>,
) -> NpcRecord {
    let name = if template.name_pool.is_empty() {
        format!("Agent-{}", &id.to_string()[..8])
    } else {
        let idx = rng.range_u64(template.name_pool.len() as u64) as usize;
        template.name_pool[idx].clone()
    };

    let mut npc = make_npc_from_entity(id, name, template.species.clone(), position, template);

    let min_age = template.age_range.0.min(template.age_range.1);
    let max_age = template.age_range.0.max(template.age_range.1);
    let span = u64::from(max_age.saturating_sub(min_age)).saturating_add(1);
    npc.age = min_age.saturating_add(rng.range_u64(span) as u32);
    npc.appearance_seed = rng.next_u64();

    let rand_traits = PersonalityTraits::randomize(rng);
    let b = template.personality_baseline;
    npc.personality = PersonalityTraits {
        aggression: (b.aggression * 0.5 + rand_traits.aggression * 0.5),
        empathy: (b.empathy * 0.5 + rand_traits.empathy * 0.5),
        courage: (b.courage * 0.5 + rand_traits.courage * 0.5),
        fear: (b.fear * 0.5 + rand_traits.fear * 0.5),
        trust: (b.trust * 0.5 + rand_traits.trust * 0.5),
        loyalty: (b.loyalty * 0.5 + rand_traits.loyalty * 0.5),
        greed: (b.greed * 0.5 + rand_traits.greed * 0.5),
        curiosity: (b.curiosity * 0.5 + rand_traits.curiosity * 0.5),
        intelligence: (b.intelligence * 0.5 + rand_traits.intelligence * 0.5),
        independence: (b.independence * 0.5 + rand_traits.independence * 0.5),
        risk_tolerance: (b.risk_tolerance * 0.5 + rand_traits.risk_tolerance * 0.5),
    }
    .clamped();

    if !template.voice_profiles.is_empty() {
        let v_idx = rng.range_u64(template.voice_profiles.len() as u64) as usize;
        npc.voice_profile = template.voice_profiles[v_idx].clone();
    }
    npc.facing_yaw_rad = rng.range_f32(0.0, std::f32::consts::TAU);
    npc.faction = faction;
    npc.home_settlement = home_settlement;
    if let Some(f_id) = faction {
        npc.knowledge.record_faction(f_id);
    }
    npc
}

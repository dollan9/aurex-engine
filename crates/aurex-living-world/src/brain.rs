#![forbid(unsafe_code)]

use crate::npc::NpcRecord;
use aurex_core::{DeterministicRng, EngineError, EngineResult, EntityUuid};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// All supported node primitives inside an offline hybrid Utility + GOAP + BT `BrainGraph`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainNodeKind {
    Perception,
    Vision,
    Hearing,
    Memory,
    Knowledge,
    Personality,
    Emotions,
    Needs,
    Relationships,
    Goals,
    RiskAssessment,
    UtilityScoring,
    ActionPlanning,
    Navigation,
    Wander,
    Explore,
    Observe,
    Investigate,
    Hide,
    Flee,
    Attack,
    Defend,
    Trade,
    Recruit,
    Negotiate,
    Communicate,
    Betray,
    Build,
    GatherResources,
    Eat,
    Drink,
    Sleep,
    GroupBehavior,
    FactionDecisions,
    RandomProbability,
    CustomRustLogic(String),
}

impl BrainNodeKind {
    /// Returns the canonical action name if this node represents a selectable action.
    #[must_use]
    pub fn action_label(&self) -> Option<String> {
        let label = match self {
            Self::Navigation => "navigate",
            Self::Wander => "wander",
            Self::Explore => "explore",
            Self::Observe => "observe",
            Self::Investigate => "investigate",
            Self::Hide => "hide",
            Self::Flee => "flee",
            Self::Attack => "attack",
            Self::Defend => "defend",
            Self::Trade => "trade",
            Self::Recruit => "recruit",
            Self::Negotiate => "negotiate",
            Self::Communicate => "communicate",
            Self::Betray => "betray",
            Self::Build => "build",
            Self::GatherResources => "gather_resources",
            Self::Eat => "eat",
            Self::Drink => "drink",
            Self::Sleep => "sleep",
            Self::GroupBehavior => "group_behavior",
            Self::FactionDecisions => "faction_decisions",
            Self::CustomRustLogic(name) => return Some(format!("custom:{name}")),
            _ => return None,
        };
        Some(label.to_string())
    }
}

/// Individual node inside a serializable `BrainGraph`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainNode {
    pub id: String,
    pub kind: BrainNodeKind,
    pub label: String,
    pub weight: f32,
    #[serde(default)]
    pub params: BTreeMap<String, serde_json::Value>,
}

/// Directed weighted connection between two nodes inside a `BrainGraph`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainEdge {
    pub from_node: String,
    pub to_node: String,
    pub weight: f32,
    #[serde(default)]
    pub condition: Option<String>,
}

/// Serializable autonomous NPC brain graph matching `schemas/brain.schema.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainGraph {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub blackboard_defaults: BTreeMap<String, serde_json::Value>,
    pub nodes: Vec<BrainNode>,
    pub edges: Vec<BrainEdge>,
}

impl BrainGraph {
    /// Builds a general-purpose offline autonomous `BrainGraph` using Utility + GOAP + BT nodes.
    #[must_use]
    pub fn default_autonomous(id: impl Into<String>) -> Self {
        let id_str = id.into();
        let node_defs = vec![
            ("perception", BrainNodeKind::Perception, "Perception", 1.0),
            ("needs", BrainNodeKind::Needs, "Needs", 1.0),
            (
                "personality",
                BrainNodeKind::Personality,
                "Personality",
                1.0,
            ),
            (
                "risk",
                BrainNodeKind::RiskAssessment,
                "Risk Assessment",
                1.0,
            ),
            (
                "utility",
                BrainNodeKind::UtilityScoring,
                "Utility Scoring",
                1.0,
            ),
            (
                "plan",
                BrainNodeKind::ActionPlanning,
                "Action Planning",
                1.0,
            ),
            ("eat", BrainNodeKind::Eat, "Eat", 1.0),
            ("drink", BrainNodeKind::Drink, "Drink", 1.0),
            ("sleep", BrainNodeKind::Sleep, "Sleep", 1.0),
            ("flee", BrainNodeKind::Flee, "Flee", 1.0),
            ("hide", BrainNodeKind::Hide, "Hide", 0.9),
            ("attack", BrainNodeKind::Attack, "Attack", 1.0),
            ("defend", BrainNodeKind::Defend, "Defend", 1.0),
            ("trade", BrainNodeKind::Trade, "Trade", 0.85),
            (
                "communicate",
                BrainNodeKind::Communicate,
                "Communicate",
                0.85,
            ),
            ("betray", BrainNodeKind::Betray, "Betray", 0.9),
            (
                "gather",
                BrainNodeKind::GatherResources,
                "Gather Resources",
                0.95,
            ),
            ("explore", BrainNodeKind::Explore, "Explore", 0.8),
            ("wander", BrainNodeKind::Wander, "Wander", 0.5),
            ("group", BrainNodeKind::GroupBehavior, "Group Behavior", 0.9),
        ];

        let nodes = node_defs
            .into_iter()
            .map(|(nid, kind, label, weight)| BrainNode {
                id: nid.to_string(),
                kind,
                label: label.to_string(),
                weight,
                params: BTreeMap::new(),
            })
            .collect();

        let edges = vec![
            BrainEdge {
                from_node: "needs".to_string(),
                to_node: "eat".to_string(),
                weight: 1.2,
                condition: None,
            },
            BrainEdge {
                from_node: "needs".to_string(),
                to_node: "drink".to_string(),
                weight: 1.25,
                condition: None,
            },
            BrainEdge {
                from_node: "needs".to_string(),
                to_node: "sleep".to_string(),
                weight: 1.1,
                condition: None,
            },
            BrainEdge {
                from_node: "risk".to_string(),
                to_node: "flee".to_string(),
                weight: 1.2,
                condition: None,
            },
            BrainEdge {
                from_node: "personality".to_string(),
                to_node: "attack".to_string(),
                weight: 1.0,
                condition: None,
            },
        ];

        Self {
            schema_version: 1,
            id: id_str.clone(),
            name: format!("Autonomous Brain ({id_str})"),
            blackboard_defaults: BTreeMap::new(),
            nodes,
            edges,
        }
    }

    pub fn to_json(&self) -> EngineResult<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(json: &str) -> EngineResult<Self> {
        let graph: Self = serde_json::from_str(json)?;
        if graph.schema_version < 1 {
            return Err(EngineError::validation(
                "BrainGraph schema_version must be >= 1",
            ));
        }
        Ok(graph)
    }
}

/// Explainable trace of the most recent brain decision for `BrainDebugger` & Inspector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionTrace {
    pub chosen_action: String,
    pub utility_scores: BTreeMap<String, f32>,
    pub reasoning_steps: Vec<String>,
    pub sim_tick: u64,
}

/// Local environmental and social context supplied to `BrainEvaluator`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainContext {
    pub sim_tick: u64,
    pub nearby_threat_level: f32,
    pub nearby_ally_count: usize,
    pub nearby_hostile: Option<EntityUuid>,
    pub nearby_food_available: bool,
    pub nearby_water_available: bool,
    pub nearby_trade_partner: bool,
    pub is_night: bool,
    pub betrayal_risk: f32,
    pub species_pack_behavior: bool,
    pub species_nocturnal_boost: f32,
    pub species_can_use_tools: bool,
}

impl Default for BrainContext {
    fn default() -> Self {
        Self {
            sim_tick: 0,
            nearby_threat_level: 0.0,
            nearby_ally_count: 0,
            nearby_hostile: None,
            nearby_food_available: false,
            nearby_water_available: false,
            nearby_trade_partner: false,
            is_night: false,
            betrayal_risk: 0.0,
            species_pack_behavior: false,
            species_nocturnal_boost: 1.0,
            species_can_use_tools: true,
        }
    }
}

/// Registered native Rust callback for `BrainNodeKind::CustomRustLogic(name)`.
pub type CustomBrainNodeFn = Arc<
    dyn Fn(&NpcRecord, &BrainContext, &BTreeMap<String, serde_json::Value>) -> f32 + Send + Sync,
>;

/// Registry mapping custom brain node names to compiled Rust evaluation functions.
#[derive(Default, Clone)]
pub struct CustomBrainRegistry {
    handlers: BTreeMap<String, CustomBrainNodeFn>,
}

impl std::fmt::Debug for CustomBrainRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomBrainRegistry")
            .field(
                "registered_nodes",
                &self.handlers.keys().collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl CustomBrainRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, name: impl Into<String>, func: CustomBrainNodeFn) {
        self.handlers.insert(name.into(), func);
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&CustomBrainNodeFn> {
        self.handlers.get(name)
    }
}

/// Offline hybrid Utility + GOAP + Behavior Tree brain evaluator.
/// Requires zero external LLM calls and executes deterministically per simulation tick.
#[derive(Debug, Default, Clone, Copy)]
pub struct BrainEvaluator;

impl BrainEvaluator {
    #[must_use]
    pub fn evaluate(
        &self,
        graph: &BrainGraph,
        npc: &NpcRecord,
        ctx: &BrainContext,
        rng: &mut DeterministicRng,
        custom_registry: Option<&CustomBrainRegistry>,
    ) -> DecisionTrace {
        let mut reasoning_steps = Vec::new();
        let mut utility_scores: BTreeMap<String, f32> = BTreeMap::new();

        if !npc.alive {
            return DecisionTrace {
                chosen_action: "incapacitated".to_string(),
                utility_scores,
                reasoning_steps: vec!["Entity is not alive; skipping action planning.".to_string()],
                sim_tick: ctx.sim_tick,
            };
        }

        let health_ratio = if npc.max_health > 0.0 {
            (npc.health / npc.max_health).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let night_mult = if ctx.is_night {
            ctx.species_nocturnal_boost.max(0.5)
        } else {
            1.0
        };
        let risk_score = (ctx.nearby_threat_level
            * (1.0 - npc.personality.courage * 0.45)
            * (0.6 + npc.personality.fear * 0.6))
            .clamp(0.0, 1.5);

        let mut incoming_weights: BTreeMap<&str, f32> = BTreeMap::new();
        for edge in &graph.edges {
            let entry = incoming_weights.entry(edge.to_node.as_str()).or_insert(1.0);
            *entry = (*entry + (edge.weight - 1.0) * 0.5).clamp(0.1, 3.0);
        }

        let mut random_jitter = 0.0_f32;
        for node in &graph.nodes {
            match &node.kind {
                BrainNodeKind::Perception | BrainNodeKind::Vision | BrainNodeKind::Hearing => {
                    reasoning_steps.push(format!(
                        "Sensory[{}]: threat={:.2}, hostile={}, allies={}",
                        node.label,
                        ctx.nearby_threat_level,
                        ctx.nearby_hostile.is_some(),
                        ctx.nearby_ally_count
                    ));
                }
                BrainNodeKind::Needs => {
                    reasoning_steps.push(format!(
                        "Needs: hunger={:.2}, thirst={:.2}, fatigue={:.2}, health={:.2}",
                        npc.needs.hunger, npc.needs.thirst, npc.needs.fatigue, health_ratio
                    ));
                }
                BrainNodeKind::RiskAssessment => {
                    reasoning_steps.push(format!(
                        "RiskAssessment: computed_risk={:.2}, betrayal_risk={:.2}",
                        risk_score, ctx.betrayal_risk
                    ));
                }
                BrainNodeKind::Goals => {
                    if !npc.goals.is_empty() {
                        reasoning_steps.push(format!("ActiveGoals: {}", npc.goals.join(", ")));
                    }
                }
                BrainNodeKind::RandomProbability => {
                    random_jitter = rng.range_f32(0.0, 0.04) * node.weight.max(0.0);
                }
                _ => {}
            }
        }

        // Score all action nodes in the BrainGraph using Utility + GOAP preconditions + BT gates.
        for node in &graph.nodes {
            let Some(action_name) = node.kind.action_label() else {
                continue;
            };

            let edge_mult = incoming_weights
                .get(node.id.as_str())
                .copied()
                .unwrap_or(1.0);
            let raw_score = match &node.kind {
                BrainNodeKind::Eat => {
                    let deficit = 1.0 - npc.needs.hunger;
                    let has_food = ctx.nearby_food_available
                        || npc.inventory.get("rations").copied().unwrap_or(0) > 0;
                    if has_food && deficit > 0.1 {
                        deficit * 1.35 + if deficit > 0.7 { 0.45 } else { 0.0 }
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Drink => {
                    let deficit = 1.0 - npc.needs.thirst;
                    let has_water = ctx.nearby_water_available
                        || npc.inventory.get("water").copied().unwrap_or(0) > 0;
                    if has_water && deficit > 0.1 {
                        deficit * 1.45 + if deficit > 0.75 { 0.50 } else { 0.0 }
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Sleep => {
                    let deficit = 1.0 - npc.needs.fatigue;
                    if ctx.nearby_threat_level < 0.25 && deficit > 0.25 {
                        deficit * 1.15
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Flee => {
                    if ctx.nearby_threat_level > 0.2 {
                        (risk_score * 0.9 + (1.0 - health_ratio) * 0.75)
                            * (1.0 - npc.personality.courage * 0.4)
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Hide => {
                    if ctx.nearby_threat_level > 0.15 {
                        (risk_score * 0.7 + npc.stealth_factor * 0.4)
                            * (1.0 - npc.personality.aggression * 0.3)
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Attack => {
                    if ctx.nearby_hostile.is_some() {
                        let pack_bonus = if ctx.species_pack_behavior {
                            (ctx.nearby_ally_count as f32 * 0.08).min(0.4)
                        } else {
                            0.0
                        };
                        (npc.personality.aggression * 0.75
                            + npc.personality.courage * 0.45
                            + health_ratio * 0.35
                            + pack_bonus)
                            * night_mult
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Defend => {
                    if ctx.nearby_threat_level > 0.1 {
                        npc.personality.loyalty * 0.55
                            + npc.personality.courage * 0.40
                            + (1.0 - npc.needs.safety) * 0.35
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Trade => {
                    if ctx.nearby_trade_partner && ctx.nearby_threat_level < 0.2 {
                        0.45 + npc.personality.greed * 0.40 + npc.personality.trust * 0.25
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Communicate => {
                    if ctx.nearby_ally_count > 0 && ctx.nearby_threat_level < 0.3 {
                        (1.0 - npc.needs.social) * 0.65 + npc.personality.empathy * 0.35
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Negotiate | BrainNodeKind::Recruit => {
                    if ctx.nearby_ally_count > 0 && ctx.species_can_use_tools {
                        0.30 + npc.personality.intelligence * 0.45
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Betray => {
                    if ctx.betrayal_risk >= 0.60 {
                        ctx.betrayal_risk * 1.45
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::GatherResources => {
                    let need_supplies = (1.0 - npc.needs.hunger) * 0.6
                        + if npc.inventory.get("rations").copied().unwrap_or(0) == 0 {
                            0.35
                        } else {
                            0.0
                        };
                    if ctx.nearby_threat_level < 0.35 {
                        (0.25 + need_supplies) * (0.7 + npc.personality.greed * 0.3)
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Build => {
                    if ctx.species_can_use_tools
                        && ctx.nearby_threat_level < 0.2
                        && npc
                            .goals
                            .iter()
                            .any(|g| g.contains("build") || g.contains("fortify"))
                    {
                        0.65 + npc.personality.intelligence * 0.25
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Investigate | BrainNodeKind::Observe => {
                    if ctx.nearby_threat_level > 0.05 && ctx.nearby_threat_level < 0.45 {
                        npc.personality.curiosity * 0.65 + npc.personality.risk_tolerance * 0.25
                    } else {
                        npc.personality.curiosity * 0.25
                    }
                }
                BrainNodeKind::Explore => {
                    0.18 + npc.personality.curiosity * 0.45 + npc.personality.independence * 0.20
                }
                BrainNodeKind::GroupBehavior => {
                    if ctx.species_pack_behavior && ctx.nearby_ally_count > 0 {
                        (0.45 + (ctx.nearby_ally_count as f32 * 0.06).min(0.35)) * night_mult
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::FactionDecisions => {
                    if npc.faction.is_some() && ctx.nearby_threat_level < 0.3 {
                        0.30 + npc.personality.loyalty * 0.35
                    } else {
                        0.0
                    }
                }
                BrainNodeKind::Navigation | BrainNodeKind::Wander => 0.15 + random_jitter,
                BrainNodeKind::CustomRustLogic(name) => {
                    if let Some(reg) = custom_registry
                        && let Some(func) = reg.get(name)
                    {
                        func(npc, ctx, &node.params)
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            };

            let weighted = (raw_score * node.weight.max(0.0) * edge_mult).max(0.0);
            utility_scores
                .entry(action_name)
                .and_modify(|prev| *prev = prev.max(weighted))
                .or_insert(weighted);
        }

        let chosen_action = utility_scores
            .iter()
            .max_by(|a, b| a.1.total_cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(k, _)| k.clone())
            .unwrap_or_else(|| "wander".to_string());

        reasoning_steps.push(format!("ActionPlanning: selected '{chosen_action}'"));

        DecisionTrace {
            chosen_action,
            utility_scores,
            reasoning_steps,
            sim_tick: ctx.sim_tick,
        }
    }
}

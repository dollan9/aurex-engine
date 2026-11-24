#![forbid(unsafe_code)]

//! Data-driven Living World simulation engine providing O(1) spatial hashing,
//! 34-field inspectable `NpcRecord`s, non-omniscient perception and memory,
//! offline hybrid Utility/GOAP/BT `BrainGraph` evaluation, autonomous factions,
//! multi-round offscreen raids with mid-raid `SimLod0` promotion, and pooled
//! species/population management.

pub mod brain;
pub mod factions;
pub mod npc;
pub mod perception;
pub mod population;
pub mod simulation;
pub mod spatial;

pub use brain::{
    BrainContext, BrainEdge, BrainEvaluator, BrainGraph, BrainNode, BrainNodeKind,
    CustomBrainNodeFn, CustomBrainRegistry, DecisionTrace,
};
pub use factions::{
    ActiveRaidState, BuildingPopulationSlot, BuildingRecord, DiplomacyState, FactionRecord,
    OffscreenRaidEngine, RaidRoundOutcome, SettlementRecord, TradeCaravan,
};
pub use npc::{
    KnowledgeSet, KnownEntityInfo, MemoryEntry, NpcMemory, NpcNeeds, NpcRecord, NpcTemplate,
    PersonalityTraits, RelationshipGraph, RelationshipRecord, TrustDeedKind, make_npc_from_entity,
    randomize_npc,
};
pub use perception::{
    EmergentWorldRules, EnvironmentFactors, PerceivedTarget, PerceptionEngine, PerceptionOutcome,
    SoundEmission, TrailSignal,
};
pub use population::{PopulationGroup, SpeciesDefinition};
pub use simulation::{LivingWorldSimulation, WorldSimEvent};
pub use spatial::SpatialHashGrid;

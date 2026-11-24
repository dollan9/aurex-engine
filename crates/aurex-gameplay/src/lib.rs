#![forbid(unsafe_code)]

//! Toggleable gameplay modules, runtime UI tree & localization, and
//! authoritative loopback/chunk-interest networking for Aurex Engine.

pub mod modules;
pub mod networking;
pub mod systems;
pub mod ui_runtime;

pub use modules::{GameplayModuleId, GameplayModuleRegistry};
pub use networking::{
    ClientAction, ClientConnection, InterestArea, NetRole, NetworkSession, ReplicationPacket,
};
pub use systems::{
    BuildingBlueprint, CombatResolver, CombatTarget, CraftingRecipe, CraftingStation, CropPlot,
    CropStage, DamageReport, DamageType, DestructionEvent, DialogueChoice, DialogueGraph,
    DialogueNode, EconomyMarket, IngredientSpec, Interactable, InventoryComponent, ItemStack,
    LootEntry, LootTable, MarketCommodity, PlacedBuilding, PowerGrid, PowerGridReport, PowerNode,
    PowerNodeKind, ProgressionState, QuestEntry, QuestLog, QuestObjective, QuestStatus,
    ReputationLedger, ReputationStanding, SkillNodeSpec, SkillTree, StatusEffect, StatusEffectSet,
    SurvivalStats, VehicleState, WeaponSpec, apply_structural_damage, emit_destruction_event,
    place_building,
};
pub use ui_runtime::{
    RuntimeUiCanvas, RuntimeUiWidget, RuntimeUiWidgetKind, UiAnchor, UiDataBinding, UiRect,
};

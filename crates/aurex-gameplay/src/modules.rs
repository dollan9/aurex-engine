#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use aurex_core::{EngineError, EngineResult, ProjectId};
use serde::{Deserialize, Serialize};

/// All 19 independently toggleable gameplay modules supported by Aurex Engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GameplayModuleId {
    Inventory,
    Crafting,
    Progression,
    SkillTrees,
    Combat,
    Weapons,
    Building,
    Destruction,
    Vehicles,
    Interaction,
    Quests,
    Dialogue,
    Survival,
    StatusEffects,
    Economy,
    Loot,
    Farming,
    Reputation,
    Electricity,
}

impl GameplayModuleId {
    pub const ALL: [Self; 19] = [
        Self::Inventory,
        Self::Crafting,
        Self::Progression,
        Self::SkillTrees,
        Self::Combat,
        Self::Weapons,
        Self::Building,
        Self::Destruction,
        Self::Vehicles,
        Self::Interaction,
        Self::Quests,
        Self::Dialogue,
        Self::Survival,
        Self::StatusEffects,
        Self::Economy,
        Self::Loot,
        Self::Farming,
        Self::Reputation,
        Self::Electricity,
    ];

    #[must_use]
    pub const fn all() -> &'static [Self; 19] {
        &Self::ALL
    }

    #[must_use]
    pub const fn id_str(self) -> &'static str {
        match self {
            Self::Inventory => "inventory",
            Self::Crafting => "crafting",
            Self::Progression => "progression",
            Self::SkillTrees => "skill_trees",
            Self::Combat => "combat",
            Self::Weapons => "weapons",
            Self::Building => "building",
            Self::Destruction => "destruction",
            Self::Vehicles => "vehicles",
            Self::Interaction => "interaction",
            Self::Quests => "quests",
            Self::Dialogue => "dialogue",
            Self::Survival => "survival",
            Self::StatusEffects => "status_effects",
            Self::Economy => "economy",
            Self::Loot => "loot",
            Self::Farming => "farming",
            Self::Reputation => "reputation",
            Self::Electricity => "electricity",
        }
    }

    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Inventory => "Inventory",
            Self::Crafting => "Crafting",
            Self::Progression => "Progression",
            Self::SkillTrees => "Skill Trees",
            Self::Combat => "Combat",
            Self::Weapons => "Weapons",
            Self::Building => "Building",
            Self::Destruction => "Destruction",
            Self::Vehicles => "Vehicles",
            Self::Interaction => "Interaction",
            Self::Quests => "Quests",
            Self::Dialogue => "Dialogue",
            Self::Survival => "Survival",
            Self::StatusEffects => "Status Effects",
            Self::Economy => "Economy",
            Self::Loot => "Loot",
            Self::Farming => "Farming",
            Self::Reputation => "Reputation",
            Self::Electricity => "Electricity",
        }
    }
}

/// Per-project registry controlling which gameplay modules are active without modifying engine core.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameplayModuleRegistry {
    projects: BTreeMap<ProjectId, BTreeSet<GameplayModuleId>>,
}

impl GameplayModuleRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self {
            projects: BTreeMap::new(),
        }
    }

    pub fn register_project(
        &mut self,
        project_id: ProjectId,
        modules: impl IntoIterator<Item = GameplayModuleId>,
    ) {
        let set: BTreeSet<GameplayModuleId> = modules.into_iter().collect();
        self.projects.insert(project_id, set);
    }

    pub fn enable(&mut self, project_id: ProjectId, module: GameplayModuleId) {
        self.projects.entry(project_id).or_default().insert(module);
    }

    pub fn disable(&mut self, project_id: ProjectId, module: GameplayModuleId) {
        if let Some(set) = self.projects.get_mut(&project_id) {
            set.remove(&module);
        }
    }

    pub fn set_enabled(&mut self, project_id: ProjectId, module: GameplayModuleId, enabled: bool) {
        if enabled {
            self.enable(project_id, module);
        } else {
            self.disable(project_id, module);
        }
    }

    pub fn enable_all(&mut self, project_id: ProjectId) {
        let set: BTreeSet<GameplayModuleId> = GameplayModuleId::ALL.into_iter().collect();
        self.projects.insert(project_id, set);
    }

    pub fn disable_all(&mut self, project_id: ProjectId) {
        self.projects.insert(project_id, BTreeSet::new());
    }

    #[must_use]
    pub fn is_enabled(&self, project_id: ProjectId, module: GameplayModuleId) -> bool {
        self.projects
            .get(&project_id)
            .is_some_and(|set| set.contains(&module))
    }

    #[must_use]
    pub fn enabled_modules(&self, project_id: ProjectId) -> Vec<GameplayModuleId> {
        self.projects
            .get(&project_id)
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn require_enabled(
        &self,
        project_id: ProjectId,
        module: GameplayModuleId,
    ) -> EngineResult<()> {
        if self.is_enabled(project_id, module) {
            Ok(())
        } else {
            Err(EngineError::permission_denied(format!(
                "Gameplay module '{}' is disabled for project {}",
                module.id_str(),
                project_id
            )))
        }
    }
}

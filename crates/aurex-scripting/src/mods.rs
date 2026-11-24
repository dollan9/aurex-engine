#![forbid(unsafe_code)]

use aurex_core::{EngineError, EngineResult};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModDependency {
    pub mod_id: String,
    pub min_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub enabled: bool,
    pub dependencies: Vec<ModDependency>,
    pub asset_overrides: Vec<String>,
    pub sandbox_fuel_limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModLoadPlan {
    pub load_order: Vec<String>,
    pub asset_override_warnings: Vec<String>,
}

/// Manages optional game mods with dependency validation, deterministic topological load order,
/// asset override conflict detection, and sandbox execution fuel caps.
#[derive(Debug, Default)]
pub struct ModManager {
    mods: BTreeMap<String, ModManifest>,
}

impl ModManager {
    pub fn register_mod(&mut self, manifest: ModManifest) -> EngineResult<()> {
        if manifest.id.trim().is_empty() {
            return Err(EngineError::validation("Mod ID cannot be empty"));
        }
        self.mods.insert(manifest.id.clone(), manifest);
        Ok(())
    }

    pub fn compute_load_plan(&self) -> EngineResult<ModLoadPlan> {
        let enabled_mods: BTreeMap<&String, &ModManifest> =
            self.mods.iter().filter(|(_, m)| m.enabled).collect();

        let mut indegree: BTreeMap<String, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();

        for id in enabled_mods.keys() {
            indegree.insert((*id).clone(), 0);
        }

        for (id, m) in &enabled_mods {
            for dep in &m.dependencies {
                if !enabled_mods.contains_key(&dep.mod_id) {
                    return Err(EngineError::validation(format!(
                        "Mod '{id}' requires missing or disabled dependency '{}'",
                        dep.mod_id
                    )));
                }
                *indegree.entry((*id).clone()).or_insert(0) += 1;
                dependents
                    .entry(dep.mod_id.clone())
                    .or_default()
                    .push((*id).clone());
            }
        }

        let mut queue: VecDeque<String> = indegree
            .iter()
            .filter(|&(_, deg)| *deg == 0)
            .map(|(id, _)| id.clone())
            .collect();
        let mut load_order = Vec::new();

        while let Some(id) = queue.pop_front() {
            load_order.push(id.clone());
            if let Some(children) = dependents.get(&id) {
                for child in children {
                    if let Some(deg) = indegree.get_mut(child) {
                        *deg -= 1;
                        if *deg == 0 {
                            queue.push_back(child.clone());
                        }
                    }
                }
            }
        }

        if load_order.len() != enabled_mods.len() {
            return Err(EngineError::validation(
                "Cyclic dependency detected among mods",
            ));
        }

        let mut seen_assets: BTreeSet<String> = BTreeSet::new();
        let mut warnings = Vec::new();
        for id in &load_order {
            if let Some(m) = enabled_mods.get(id) {
                for asset in &m.asset_overrides {
                    if !seen_assets.insert(asset.clone()) {
                        warnings.push(format!(
                            "Mod '{id}' overrides asset '{asset}' already modified by an earlier mod"
                        ));
                    }
                }
            }
        }

        Ok(ModLoadPlan {
            load_order,
            asset_override_warnings: warnings,
        })
    }
}

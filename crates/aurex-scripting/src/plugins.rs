#![forbid(unsafe_code)]

use aurex_core::EngineResult;
use aurex_ecs::ComponentRegistry;
use aurex_sdk::{CustomSystem, EnginePlugin, PluginManifest};
use std::collections::BTreeMap;

/// Hosts dynamically registered editor/gameplay plugins, custom systems, and extensions.
#[derive(Default)]
pub struct PluginRegistry {
    manifests: BTreeMap<String, PluginManifest>,
    plugins: Vec<Box<dyn EnginePlugin>>,
    systems: Vec<Box<dyn CustomSystem>>,
}

impl PluginRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_plugin(
        &mut self,
        plugin: Box<dyn EnginePlugin>,
        component_registry: &mut ComponentRegistry,
    ) -> EngineResult<()> {
        let manifest = plugin.manifest();
        plugin.register_components(component_registry)?;
        self.manifests.insert(manifest.id.clone(), manifest);
        self.plugins.push(plugin);
        Ok(())
    }

    pub fn register_system(&mut self, system: Box<dyn CustomSystem>) {
        self.systems.push(system);
    }

    #[must_use]
    pub fn list_plugins(&self) -> Vec<&PluginManifest> {
        self.manifests.values().collect()
    }

    #[must_use]
    pub fn system_count(&self) -> usize {
        self.systems.len()
    }
}

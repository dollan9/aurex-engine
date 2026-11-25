#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Rendering quality preset selectable per project and dynamically adaptable at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderingProfile {
    LowSpec,
    #[default]
    Balanced,
    High,
    Ultra,
    Headless,
}

/// Hardware resource budgets enforced by streaming, simulation, and rendering subsystems.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerformanceBudgetConfig {
    pub target_fps: u32,
    pub max_gpu_upload_bytes_per_frame: usize,
    pub max_vram_asset_cache_mb: usize,
    pub max_ram_asset_cache_mb: usize,
    pub max_simulation_step_ms: f32,
    pub max_physics_bodies_active: usize,
    pub max_event_history_entries: usize,
    pub dynamic_resolution_scale_min: f32,
}

impl Default for PerformanceBudgetConfig {
    fn default() -> Self {
        Self {
            target_fps: 60,
            max_gpu_upload_bytes_per_frame: 4 * 1024 * 1024,
            max_vram_asset_cache_mb: 1024,
            max_ram_asset_cache_mb: 1536,
            max_simulation_step_ms: 8.0,
            max_physics_bodies_active: 4096,
            max_event_history_entries: 10_000,
            dynamic_resolution_scale_min: 0.70,
        }
    }
}

/// Global user-level editor and engine configuration persisted in `~/.config/aurex-engine/settings.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineSettings {
    pub theme: String,
    pub default_projects_dir: String,
    pub auto_save_interval_secs: u64,
    pub vsync: bool,
    pub render_profile: RenderingProfile,
    pub budgets: PerformanceBudgetConfig,
    pub enable_local_ipc: bool,
    pub ipc_port: u16,
    pub enable_drack_dev_bridge: bool,
    pub blender_executable: String,
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            theme: "industrial_dark".to_string(),
            default_projects_dir: "/home/dollan/Workspace/DorexProjects".to_string(),
            auto_save_interval_secs: 120,
            vsync: true,
            render_profile: RenderingProfile::Balanced,
            budgets: PerformanceBudgetConfig::default(),
            enable_local_ipc: true,
            ipc_port: 49210,
            enable_drack_dev_bridge: true,
            blender_executable: "blender".to_string(),
        }
    }
}

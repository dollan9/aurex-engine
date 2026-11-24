#![forbid(unsafe_code)]

use crate::metrics::FrameMetricsSummary;
use aurex_core::{PerformanceBudgetConfig, RenderingProfile};
use serde::{Deserialize, Serialize};

/// Outcome of an adaptive performance evaluation step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdaptationAction {
    Unchanged,
    SteppedDown {
        from: RenderingProfile,
        to: RenderingProfile,
    },
    SteppedUp {
        from: RenderingProfile,
        to: RenderingProfile,
    },
}

/// Configuration thresholds for `AdaptivePerformanceController`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AdaptiveControllerConfig {
    /// Minimum recorded samples required before evaluating quality adjustments.
    pub min_samples: usize,
    /// Consecutive over-budget evaluation windows before stepping down quality.
    pub downgrade_windows: u32,
    /// Consecutive under-budget evaluation windows before stepping up quality.
    pub upgrade_windows: u32,
    /// Ratio above target frame time (`1000 / target_fps`) considered over-budget.
    pub over_budget_ratio: f32,
    /// Ratio below target frame time considered safe to step up quality.
    pub under_budget_ratio: f32,
    /// Highest profile allowed during automatic upgrades.
    pub max_profile: RenderingProfile,
}

impl Default for AdaptiveControllerConfig {
    fn default() -> Self {
        Self {
            min_samples: 10,
            downgrade_windows: 3,
            upgrade_windows: 10,
            over_budget_ratio: 1.05,
            under_budget_ratio: 0.70,
            max_profile: RenderingProfile::Ultra,
        }
    }
}

/// Dynamically adapts `RenderingProfile` and `PerformanceBudgetConfig` when sustained
/// P95 frame times exceed or fall comfortably below the target frame budget.
#[derive(Debug, Clone)]
pub struct AdaptivePerformanceController {
    config: AdaptiveControllerConfig,
    consecutive_over_budget: u32,
    consecutive_under_budget: u32,
}

impl Default for AdaptivePerformanceController {
    fn default() -> Self {
        Self::new()
    }
}

impl AdaptivePerformanceController {
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(AdaptiveControllerConfig::default())
    }

    #[must_use]
    pub fn with_config(config: AdaptiveControllerConfig) -> Self {
        Self {
            config,
            consecutive_over_budget: 0,
            consecutive_under_budget: 0,
        }
    }

    #[must_use]
    pub fn config(&self) -> &AdaptiveControllerConfig {
        &self.config
    }

    /// Evaluate the latest `FrameMetricsSummary` against `budgets.target_fps` and adjust
    /// `profile` and `budgets` when sustained pressure or headroom is detected.
    pub fn evaluate(
        &mut self,
        summary: &FrameMetricsSummary,
        profile: &mut RenderingProfile,
        budgets: &mut PerformanceBudgetConfig,
    ) -> AdaptationAction {
        if *profile == RenderingProfile::Headless
            || summary.sample_count < self.config.min_samples
            || !summary.frame_ms_p95.is_finite()
            || summary.frame_ms_p95 <= 0.0
        {
            return AdaptationAction::Unchanged;
        }

        let target_frame_ms = 1000.0 / (budgets.target_fps.max(1) as f32);
        let over_threshold_ms = target_frame_ms * self.config.over_budget_ratio;
        let under_threshold_ms = target_frame_ms * self.config.under_budget_ratio;

        if summary.frame_ms_p95 > over_threshold_ms {
            self.consecutive_over_budget = self.consecutive_over_budget.saturating_add(1);
            self.consecutive_under_budget = 0;

            if self.consecutive_over_budget >= self.config.downgrade_windows {
                self.consecutive_over_budget = 0;
                if let Some(next_profile) = step_down_profile(*profile) {
                    let prev = *profile;
                    *profile = next_profile;
                    apply_profile_budgets(next_profile, budgets);
                    return AdaptationAction::SteppedDown {
                        from: prev,
                        to: next_profile,
                    };
                }
            }
        } else if summary.frame_ms_p95 < under_threshold_ms {
            self.consecutive_under_budget = self.consecutive_under_budget.saturating_add(1);
            self.consecutive_over_budget = 0;

            if self.consecutive_under_budget >= self.config.upgrade_windows {
                self.consecutive_under_budget = 0;
                if let Some(next_profile) = step_up_profile(*profile, self.config.max_profile) {
                    let prev = *profile;
                    *profile = next_profile;
                    apply_profile_budgets(next_profile, budgets);
                    return AdaptationAction::SteppedUp {
                        from: prev,
                        to: next_profile,
                    };
                }
            }
        } else {
            self.consecutive_over_budget = 0;
            self.consecutive_under_budget = 0;
        }

        AdaptationAction::Unchanged
    }

    pub fn reset_counters(&mut self) {
        self.consecutive_over_budget = 0;
        self.consecutive_under_budget = 0;
    }
}

fn profile_rank(profile: RenderingProfile) -> Option<u8> {
    match profile {
        RenderingProfile::LowSpec => Some(0),
        RenderingProfile::Balanced => Some(1),
        RenderingProfile::High => Some(2),
        RenderingProfile::Ultra => Some(3),
        RenderingProfile::Headless => None,
    }
}

fn step_down_profile(current: RenderingProfile) -> Option<RenderingProfile> {
    match current {
        RenderingProfile::Ultra => Some(RenderingProfile::High),
        RenderingProfile::High => Some(RenderingProfile::Balanced),
        RenderingProfile::Balanced => Some(RenderingProfile::LowSpec),
        RenderingProfile::LowSpec | RenderingProfile::Headless => None,
    }
}

fn step_up_profile(
    current: RenderingProfile,
    max_profile: RenderingProfile,
) -> Option<RenderingProfile> {
    let candidate = match current {
        RenderingProfile::LowSpec => RenderingProfile::Balanced,
        RenderingProfile::Balanced => RenderingProfile::High,
        RenderingProfile::High => RenderingProfile::Ultra,
        RenderingProfile::Ultra | RenderingProfile::Headless => return None,
    };

    match (profile_rank(candidate), profile_rank(max_profile)) {
        (Some(c), Some(m)) if c <= m => Some(candidate),
        _ => None,
    }
}

fn apply_profile_budgets(profile: RenderingProfile, budgets: &mut PerformanceBudgetConfig) {
    match profile {
        RenderingProfile::LowSpec => {
            budgets.max_gpu_upload_bytes_per_frame = 2 * 1024 * 1024;
            budgets.max_vram_asset_cache_mb = 512;
            budgets.max_ram_asset_cache_mb = 768;
            budgets.max_simulation_step_ms = 6.0;
            budgets.max_physics_bodies_active = 2048;
            budgets.dynamic_resolution_scale_min = 0.50;
        }
        RenderingProfile::Balanced => {
            budgets.max_gpu_upload_bytes_per_frame = 4 * 1024 * 1024;
            budgets.max_vram_asset_cache_mb = 1024;
            budgets.max_ram_asset_cache_mb = 1536;
            budgets.max_simulation_step_ms = 8.0;
            budgets.max_physics_bodies_active = 4096;
            budgets.dynamic_resolution_scale_min = 0.70;
        }
        RenderingProfile::High => {
            budgets.max_gpu_upload_bytes_per_frame = 6 * 1024 * 1024;
            budgets.max_vram_asset_cache_mb = 1536;
            budgets.max_ram_asset_cache_mb = 2048;
            budgets.max_simulation_step_ms = 9.0;
            budgets.max_physics_bodies_active = 6144;
            budgets.dynamic_resolution_scale_min = 0.80;
        }
        RenderingProfile::Ultra => {
            budgets.max_gpu_upload_bytes_per_frame = 8 * 1024 * 1024;
            budgets.max_vram_asset_cache_mb = 2048;
            budgets.max_ram_asset_cache_mb = 3072;
            budgets.max_simulation_step_ms = 10.0;
            budgets.max_physics_bodies_active = 8192;
            budgets.dynamic_resolution_scale_min = 0.85;
        }
        RenderingProfile::Headless => {}
    }
}

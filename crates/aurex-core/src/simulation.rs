#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Simulation Level of Detail decoupled from graphics quality settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimulationLod {
    /// Full 3D meshes, skeletal animation, physics colliders, detailed sensors and AI.
    Lod0Full3D = 0,
    /// Reduced update cadence and simplified movement/physics.
    Lod1Reduced = 1,
    /// Pure data simulation: no 3D meshes, skeletons, or physics bodies loaded.
    Lod2AbstractData = 2,
    /// Group-level regional statistical / horde / population simulation.
    Lod3GroupPool = 3,
}

/// Enforces the single-authority invariant: an entity never simulates simultaneously in
/// active 3D runtime and background data simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorityState {
    ActiveRuntime3D,
    BackgroundDataSim,
}

/// Authority ownership token tracked per persistent entity or group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorityToken {
    pub state: AuthorityState,
    pub lod: SimulationLod,
    pub generation: u64,
}

impl Default for AuthorityToken {
    fn default() -> Self {
        Self {
            state: AuthorityState::BackgroundDataSim,
            lod: SimulationLod::Lod2AbstractData,
            generation: 1,
        }
    }
}

impl AuthorityToken {
    pub fn promote_to_active_3d(&mut self) -> bool {
        if self.state == AuthorityState::ActiveRuntime3D {
            return false;
        }
        self.state = AuthorityState::ActiveRuntime3D;
        self.lod = SimulationLod::Lod0Full3D;
        self.generation = self.generation.saturating_add(1);
        true
    }

    pub fn demote_to_background(&mut self, target_lod: SimulationLod) -> bool {
        if self.state == AuthorityState::BackgroundDataSim && self.lod == target_lod {
            return false;
        }
        self.state = AuthorityState::BackgroundDataSim;
        self.lod = match target_lod {
            SimulationLod::Lod0Full3D | SimulationLod::Lod1Reduced => {
                SimulationLod::Lod2AbstractData
            }
            other => other,
        };
        self.generation = self.generation.saturating_add(1);
        true
    }
}

/// Distance thresholds with hysteresis bands to prevent rapid LOD thrashing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LodHysteresisConfig {
    pub lod0_enter_m: f32,
    pub lod0_exit_m: f32,
    pub lod1_enter_m: f32,
    pub lod1_exit_m: f32,
    pub lod2_enter_m: f32,
    pub lod2_exit_m: f32,
}

impl Default for LodHysteresisConfig {
    fn default() -> Self {
        Self {
            lod0_enter_m: 80.0,
            lod0_exit_m: 100.0,
            lod1_enter_m: 180.0,
            lod1_exit_m: 220.0,
            lod2_enter_m: 800.0,
            lod2_exit_m: 950.0,
        }
    }
}

impl LodHysteresisConfig {
    /// Compute the next Simulation LOD given distance from any active focus point and current LOD.
    #[must_use]
    pub fn evaluate(&self, current: SimulationLod, distance_m: f32) -> SimulationLod {
        match current {
            SimulationLod::Lod0Full3D => {
                if distance_m > self.lod2_exit_m {
                    SimulationLod::Lod3GroupPool
                } else if distance_m > self.lod1_exit_m {
                    SimulationLod::Lod2AbstractData
                } else if distance_m > self.lod0_exit_m {
                    SimulationLod::Lod1Reduced
                } else {
                    SimulationLod::Lod0Full3D
                }
            }
            SimulationLod::Lod1Reduced => {
                if distance_m <= self.lod0_enter_m {
                    SimulationLod::Lod0Full3D
                } else if distance_m > self.lod2_exit_m {
                    SimulationLod::Lod3GroupPool
                } else if distance_m > self.lod1_exit_m {
                    SimulationLod::Lod2AbstractData
                } else {
                    SimulationLod::Lod1Reduced
                }
            }
            SimulationLod::Lod2AbstractData => {
                if distance_m <= self.lod0_enter_m {
                    SimulationLod::Lod0Full3D
                } else if distance_m <= self.lod1_enter_m {
                    SimulationLod::Lod1Reduced
                } else if distance_m > self.lod2_exit_m {
                    SimulationLod::Lod3GroupPool
                } else {
                    SimulationLod::Lod2AbstractData
                }
            }
            SimulationLod::Lod3GroupPool => {
                if distance_m <= self.lod0_enter_m {
                    SimulationLod::Lod0Full3D
                } else if distance_m <= self.lod1_enter_m {
                    SimulationLod::Lod1Reduced
                } else if distance_m <= self.lod2_enter_m {
                    SimulationLod::Lod2AbstractData
                } else {
                    SimulationLod::Lod3GroupPool
                }
            }
        }
    }
}

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Authoritative simulation clock independent of graphics frame rate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationClock {
    pub tick: u64,
    pub fixed_dt_seconds: f64,
    pub elapsed_sim_seconds: f64,
    pub time_scale: f64,
    pub paused: bool,
    /// Seconds per in-world day (default: 3600s real-time = 24h game-time at 1x, or 86400 for 1:1).
    pub seconds_per_day: f64,
}

impl Default for SimulationClock {
    fn default() -> Self {
        Self {
            tick: 0,
            fixed_dt_seconds: 1.0 / 20.0, // 20 Hz simulation default
            elapsed_sim_seconds: 0.0,
            time_scale: 1.0,
            paused: false,
            seconds_per_day: 86_400.0,
        }
    }
}

impl SimulationClock {
    #[must_use]
    pub fn with_fixed_dt(fixed_dt_seconds: f64) -> Self {
        Self {
            fixed_dt_seconds: fixed_dt_seconds.max(0.001),
            ..Self::default()
        }
    }

    /// Advance one fixed simulation step if unpaused (or force-step when debugging).
    pub fn step(&mut self, force: bool) -> f64 {
        if self.paused && !force {
            return 0.0;
        }
        let dt = self.fixed_dt_seconds * self.time_scale.max(0.0);
        self.tick = self.tick.saturating_add(1);
        self.elapsed_sim_seconds += dt;
        dt
    }

    /// Advance an arbitrary duration using fixed-size steps so behavior matches step-by-step runs.
    pub fn advance_seconds(&mut self, seconds: f64) -> u64 {
        if seconds <= 0.0 {
            return 0;
        }
        let step_dt = (self.fixed_dt_seconds * self.time_scale.max(0.001)).max(0.001);
        let steps = (seconds / step_dt).round().max(1.0) as u64;
        for _ in 0..steps {
            self.step(true);
        }
        steps
    }

    #[must_use]
    pub fn day_index(&self) -> u64 {
        (self.elapsed_sim_seconds / self.seconds_per_day.max(1.0)).floor() as u64
    }

    #[must_use]
    pub fn hour_of_day(&self) -> f64 {
        let day_rem = self.elapsed_sim_seconds % self.seconds_per_day.max(1.0);
        (day_rem / self.seconds_per_day.max(1.0)) * 24.0
    }
}

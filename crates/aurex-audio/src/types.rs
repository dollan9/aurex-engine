#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Logical mixing buses routed into the master output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioBus {
    Master,
    SFX,
    Music,
    Dialogue,
    Ambient,
}

impl AudioBus {
    /// Returns all supported mixing buses.
    #[must_use]
    pub const fn all() -> [AudioBus; 5] {
        [
            AudioBus::Master,
            AudioBus::SFX,
            AudioBus::Music,
            AudioBus::Dialogue,
            AudioBus::Ambient,
        ]
    }
}

/// Real-time mixer state managing per-bus gains, mutes, and automatic dialogue ducking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioMixerState {
    bus_volumes: BTreeMap<AudioBus, f32>,
    bus_muted: BTreeMap<AudioBus, bool>,
    pub dialogue_active: bool,
    pub ducking_db: f32,
}

impl Default for AudioMixerState {
    fn default() -> Self {
        let mut bus_volumes = BTreeMap::new();
        let mut bus_muted = BTreeMap::new();
        for bus in AudioBus::all() {
            bus_volumes.insert(bus, 1.0);
            bus_muted.insert(bus, false);
        }
        Self {
            bus_volumes,
            bus_muted,
            dialogue_active: false,
            ducking_db: -20.0,
        }
    }
}

impl AudioMixerState {
    /// Sets the linear volume of `bus`, clamped to `[0.0, 2.0]`.
    pub fn set_bus_volume(&mut self, bus: AudioBus, volume: f32) {
        let clamped = if volume.is_finite() {
            volume.clamp(0.0, 2.0)
        } else {
            1.0
        };
        self.bus_volumes.insert(bus, clamped);
    }

    /// Returns the configured linear volume of `bus` in `[0.0, 2.0]`.
    #[must_use]
    pub fn bus_volume(&self, bus: AudioBus) -> f32 {
        self.bus_volumes.get(&bus).copied().unwrap_or(1.0)
    }

    /// Sets the mute state for `bus`.
    pub fn set_bus_muted(&mut self, bus: AudioBus, muted: bool) {
        self.bus_muted.insert(bus, muted);
    }

    /// Returns whether `bus` is currently muted.
    #[must_use]
    pub fn is_bus_muted(&self, bus: AudioBus) -> bool {
        self.bus_muted.get(&bus).copied().unwrap_or(false)
    }

    /// Computes the effective linear gain for `bus`, including master gain, mutes,
    /// and automatic music ducking when `dialogue_active` is true.
    #[must_use]
    pub fn effective_bus_gain(&self, bus: AudioBus) -> f32 {
        if self.is_bus_muted(AudioBus::Master) || self.is_bus_muted(bus) {
            return 0.0;
        }
        let master = self.bus_volume(AudioBus::Master).clamp(0.0, 2.0);
        if bus == AudioBus::Master {
            return master;
        }
        let mut gain = master * self.bus_volume(bus).clamp(0.0, 2.0);
        if self.dialogue_active && bus == AudioBus::Music {
            let db = if self.ducking_db.is_finite() {
                self.ducking_db.min(0.0)
            } else {
                -20.0
            };
            gain *= 10.0_f32.powf(db / 20.0);
        }
        gain
    }
}

/// Configuration for a 3D spatial sound emitter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialEmitterConfig {
    pub id: u64,
    pub position: [f32; 3],
    pub max_distance_m: f32,
    pub occluded: bool,
    pub reverb_send: f32,
    pub bus: AudioBus,
    pub volume: f32,
    pub surface_material: Option<String>,
}

impl Default for SpatialEmitterConfig {
    fn default() -> Self {
        Self {
            id: 0,
            position: [0.0, 0.0, 0.0],
            max_distance_m: 32.0,
            occluded: false,
            reverb_send: 0.0,
            bus: AudioBus::SFX,
            volume: 1.0,
            surface_material: None,
        }
    }
}

/// Data-driven synthesis parameters for surface-specific footstep impacts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FootstepSurfaceProfile {
    pub frequency_hz: f32,
    pub duration_sec: f32,
    pub base_volume: f32,
}

impl Default for FootstepSurfaceProfile {
    fn default() -> Self {
        Self {
            frequency_hz: 160.0,
            duration_sec: 0.06,
            base_volume: 0.55,
        }
    }
}

/// Telemetry record captured when a footstep sound is triggered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FootstepEvent {
    pub id: u64,
    pub surface: String,
    pub frequency_hz: f32,
    pub duration_sec: f32,
    pub gain: f32,
    pub position: [f32; 3],
}

/// Data-driven adaptive music state preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicStatePreset {
    pub state_name: String,
    pub target_volume: f32,
    pub base_frequency_hz: f32,
}

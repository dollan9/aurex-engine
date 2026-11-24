#![forbid(unsafe_code)]

use crate::types::{
    AudioBus, AudioMixerState, FootstepEvent, FootstepSurfaceProfile, MusicStatePreset,
    SpatialEmitterConfig,
};
use aurex_core::{EngineError, EngineResult};
use glam::Vec3;
use rodio::buffer::SamplesBuffer;
use rodio::source::SineWave;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, Source, SpatialPlayer};
use std::collections::{BTreeMap, HashMap};
use std::num::NonZero;
use std::time::Duration;

const DEFAULT_EAR_OFFSET: f32 = 0.1;
const OCCLUSION_GAIN_FACTOR: f32 = 0.35;

/// Spatial audio engine backed by `rodio 0.23` with automatic virtual headless fallback.
pub struct AudioEngine {
    sink: Option<MixerDeviceSink>,
    headless: bool,
    pub mixer: AudioMixerState,
    listener_position: [f32; 3],
    listener_forward: [f32; 3],
    next_id: u64,
    emitters: HashMap<u64, SpatialEmitterConfig>,
    players: Vec<Player>,
    spatial_players: HashMap<u64, SpatialPlayer>,
    surface_profiles: BTreeMap<String, FootstepSurfaceProfile>,
    default_surface_profile: FootstepSurfaceProfile,
    music_presets: BTreeMap<String, MusicStatePreset>,
    current_music_state: String,
    last_footstep: Option<FootstepEvent>,
    virtual_voice_count: usize,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new(false)
    }
}

impl AudioEngine {
    /// Initializes the audio engine. Falls back to virtual headless mixer mode if
    /// `headless` is `true` or no OS audio output sink is available.
    #[must_use]
    pub fn new(headless: bool) -> Self {
        let (sink, effective_headless) = if headless {
            (None, true)
        } else {
            match DeviceSinkBuilder::open_default_sink() {
                Ok(mut sink) => {
                    sink.log_on_drop(false);
                    (Some(sink), false)
                }
                Err(err) => {
                    tracing::warn!(
                        "Audio output sink unavailable ({err}); running in virtual headless mixer mode"
                    );
                    (None, true)
                }
            }
        };

        Self {
            sink,
            headless: effective_headless,
            mixer: AudioMixerState::default(),
            listener_position: [0.0, 0.0, 0.0],
            listener_forward: [0.0, 0.0, -1.0],
            next_id: 1,
            emitters: HashMap::new(),
            players: Vec::new(),
            spatial_players: HashMap::new(),
            surface_profiles: default_surface_profiles(),
            default_surface_profile: FootstepSurfaceProfile::default(),
            music_presets: default_music_presets(),
            current_music_state: "ambient".to_string(),
            last_footstep: None,
            virtual_voice_count: 0,
        }
    }

    /// Returns `true` when operating in virtual headless mixer mode without hardware output.
    #[must_use]
    pub fn is_headless(&self) -> bool {
        self.headless
    }

    /// Returns the active listener position in world space.
    #[must_use]
    pub fn listener_position(&self) -> [f32; 3] {
        self.listener_position
    }

    /// Returns the normalized active listener forward direction.
    #[must_use]
    pub fn listener_forward(&self) -> [f32; 3] {
        self.listener_forward
    }

    /// Updates the 3D listener pose and syncs stereo ear positions on active spatial players.
    pub fn set_listener(&mut self, position: [f32; 3], forward: [f32; 3]) {
        self.listener_position = position;
        let fwd = Vec3::from_array(forward).normalize_or(Vec3::NEG_Z);
        self.listener_forward = fwd.to_array();

        let (left_ear, right_ear) =
            compute_ear_positions(self.listener_position, self.listener_forward);
        for player in self.spatial_players.values() {
            player.set_left_ear_position(left_ear);
            player.set_right_ear_position(right_ear);
        }
    }

    /// Plays either a provided mono PCM f32 buffer or a synthesized sine tone on `bus`.
    pub fn play_tone_or_buffer(
        &mut self,
        freq_hz: f32,
        duration_sec: f32,
        pcm_samples: Option<&[f32]>,
        sample_rate: u32,
        bus: AudioBus,
        volume: f32,
    ) -> u64 {
        let id = self.allocate_id();
        let gain = volume.clamp(0.0, 2.0) * self.mixer.effective_bus_gain(bus);
        self.virtual_voice_count += 1;

        if let Some(sink) = &self.sink {
            let player = Player::connect_new(sink.mixer());
            player.set_volume(gain);
            if let Some(samples) = pcm_samples
                && !samples.is_empty()
                && let (Some(ch), Some(sr)) = (NonZero::new(1_u16), NonZero::new(sample_rate))
            {
                player.append(SamplesBuffer::new(ch, sr, samples.to_vec()));
            } else {
                let clamped_freq = if freq_hz.is_finite() && freq_hz > 1.0 {
                    freq_hz
                } else {
                    440.0
                };
                let dur = if duration_sec.is_finite() && duration_sec > 0.005 {
                    duration_sec
                } else {
                    0.05
                };
                let source =
                    SineWave::new(clamped_freq).take_duration(Duration::from_secs_f32(dur));
                player.append(source);
            }
            self.players.push(player);
        }

        self.prune_finished();
        id
    }

    /// Validates `config` and registers a 3D spatial emitter, returning its assigned id.
    pub fn register_spatial_emitter_checked(
        &mut self,
        config: SpatialEmitterConfig,
    ) -> EngineResult<u64> {
        if !config.max_distance_m.is_finite() || config.max_distance_m <= 0.0 {
            return Err(EngineError::validation(
                "SpatialEmitterConfig max_distance_m must be finite and positive",
            ));
        }
        if !config.position.iter().all(|v| v.is_finite()) {
            return Err(EngineError::validation(
                "SpatialEmitterConfig position must contain finite coordinates",
            ));
        }
        Ok(self.register_spatial_emitter(config))
    }

    /// Registers a 3D spatial emitter and returns its assigned unique emitter id.
    pub fn register_spatial_emitter(&mut self, mut config: SpatialEmitterConfig) -> u64 {
        let id = self.allocate_id();
        config.id = id;

        if let Some(sink) = &self.sink {
            let (left_ear, right_ear) =
                compute_ear_positions(self.listener_position, self.listener_forward);
            let spatial =
                SpatialPlayer::connect_new(sink.mixer(), config.position, left_ear, right_ear);
            let (atten, _) = Self::compute_attenuation_and_pan(
                self.listener_position,
                self.listener_forward,
                config.position,
                config.max_distance_m,
                config.occluded,
            );
            let gain =
                config.volume.clamp(0.0, 2.0) * atten * self.mixer.effective_bus_gain(config.bus);
            spatial.set_volume(gain);
            self.spatial_players.insert(id, spatial);
        }

        self.emitters.insert(id, config);
        id
    }

    /// Updates an existing spatial emitter's world position.
    pub fn update_spatial_emitter_position(&mut self, id: u64, position: [f32; 3]) -> bool {
        let Some(emitter) = self.emitters.get_mut(&id) else {
            return false;
        };
        emitter.position = position;
        if let Some(player) = self.spatial_players.get(&id) {
            player.set_emitter_position(position);
            let (atten, _) = Self::compute_attenuation_and_pan(
                self.listener_position,
                self.listener_forward,
                emitter.position,
                emitter.max_distance_m,
                emitter.occluded,
            );
            let gain =
                emitter.volume.clamp(0.0, 2.0) * atten * self.mixer.effective_bus_gain(emitter.bus);
            player.set_volume(gain);
        }
        true
    }

    /// Removes a spatial emitter by id.
    pub fn remove_spatial_emitter(&mut self, id: u64) -> bool {
        self.spatial_players.remove(&id);
        self.emitters.remove(&id).is_some()
    }

    /// Retrieves a registered spatial emitter configuration.
    #[must_use]
    pub fn get_spatial_emitter(&self, id: u64) -> Option<&SpatialEmitterConfig> {
        self.emitters.get(&id)
    }

    /// Returns the number of registered spatial emitters.
    #[must_use]
    pub fn emitter_count(&self) -> usize {
        self.emitters.len()
    }

    /// Returns the total number of voices triggered in this engine instance.
    #[must_use]
    pub fn virtual_voice_count(&self) -> usize {
        self.virtual_voice_count
    }

    /// Computes distance + occlusion gain attenuation `[0.0, 1.0]` and stereo pan `[-1.0, 1.0]`.
    #[must_use]
    pub fn compute_attenuation_and_pan(
        listener_pos: [f32; 3],
        listener_fwd: [f32; 3],
        emitter_pos: [f32; 3],
        max_dist: f32,
        occluded: bool,
    ) -> (f32, f32) {
        let delta = Vec3::from_array(emitter_pos) - Vec3::from_array(listener_pos);
        let dist = delta.length();

        let mut attenuation = if !max_dist.is_finite() || max_dist <= 0.0 || dist >= max_dist {
            0.0
        } else {
            let linear = (1.0 - (dist / max_dist)).clamp(0.0, 1.0);
            let rolloff = 1.0 / (1.0 + 0.1 * dist);
            (linear * rolloff).clamp(0.0, 1.0)
        };

        if occluded {
            attenuation *= OCCLUSION_GAIN_FACTOR;
        }

        let fwd = Vec3::from_array(listener_fwd).normalize_or(Vec3::NEG_Z);
        let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
        let dir = if dist > 1e-5 {
            delta / dist
        } else {
            Vec3::ZERO
        };
        let pan = dir.dot(right).clamp(-1.0, 1.0);

        (attenuation, pan)
    }

    /// Registers or overrides a data-driven footstep surface material profile.
    pub fn register_surface_profile(
        &mut self,
        surface: impl Into<String>,
        profile: FootstepSurfaceProfile,
    ) {
        self.surface_profiles
            .insert(surface.into().to_ascii_lowercase(), profile);
    }

    /// Looks up the synthesis profile for a given surface material name.
    #[must_use]
    pub fn surface_profile(&self, surface: &str) -> &FootstepSurfaceProfile {
        let key = surface.trim().to_ascii_lowercase();
        self.surface_profiles
            .get(&key)
            .unwrap_or(&self.default_surface_profile)
    }

    /// Triggers a spatialized footstep sound mapped from a surface material name.
    pub fn trigger_footstep(&mut self, surface: &str, position: [f32; 3]) -> u64 {
        let profile = self.surface_profile(surface).clone();
        let (atten, _) = Self::compute_attenuation_and_pan(
            self.listener_position,
            self.listener_forward,
            position,
            28.0,
            false,
        );
        let effective_vol = profile.base_volume * atten;
        let id = self.play_tone_or_buffer(
            profile.frequency_hz,
            profile.duration_sec,
            None,
            48_000,
            AudioBus::SFX,
            effective_vol,
        );
        self.last_footstep = Some(FootstepEvent {
            id,
            surface: surface.trim().to_ascii_lowercase(),
            frequency_hz: profile.frequency_hz,
            duration_sec: profile.duration_sec,
            gain: effective_vol * self.mixer.effective_bus_gain(AudioBus::SFX),
            position,
        });
        id
    }

    /// Returns telemetry for the most recently triggered footstep, if any.
    #[must_use]
    pub fn last_footstep(&self) -> Option<&FootstepEvent> {
        self.last_footstep.as_ref()
    }

    /// Registers or overrides a data-driven adaptive music state preset.
    pub fn register_music_state_preset(&mut self, preset: MusicStatePreset) {
        let key = preset.state_name.to_ascii_lowercase();
        self.music_presets.insert(key, preset);
    }

    /// Switches the active adaptive music state and adjusts the `Music` bus if configured.
    pub fn set_music_state(&mut self, state_name: &str) {
        let normalized = state_name.trim().to_ascii_lowercase();
        if let Some(preset) = self.music_presets.get(&normalized) {
            self.mixer
                .set_bus_volume(AudioBus::Music, preset.target_volume);
        }
        self.current_music_state = if normalized.is_empty() {
            "ambient".to_string()
        } else {
            normalized
        };
    }

    /// Returns the active adaptive music state name.
    #[must_use]
    pub fn music_state(&self) -> &str {
        &self.current_music_state
    }

    /// Removes finished non-spatial players from memory.
    pub fn prune_finished(&mut self) {
        self.players.retain(|p| !p.empty());
    }

    fn allocate_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }
}

fn compute_ear_positions(listener_pos: [f32; 3], listener_fwd: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let pos = Vec3::from_array(listener_pos);
    let fwd = Vec3::from_array(listener_fwd).normalize_or(Vec3::NEG_Z);
    let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
    let left_ear = (pos - right * DEFAULT_EAR_OFFSET).to_array();
    let right_ear = (pos + right * DEFAULT_EAR_OFFSET).to_array();
    (left_ear, right_ear)
}

fn default_surface_profiles() -> BTreeMap<String, FootstepSurfaceProfile> {
    let mut map = BTreeMap::new();
    map.insert(
        "concrete".to_string(),
        FootstepSurfaceProfile {
            frequency_hz: 190.0,
            duration_sec: 0.05,
            base_volume: 0.65,
        },
    );
    map.insert(
        "wood".to_string(),
        FootstepSurfaceProfile {
            frequency_hz: 145.0,
            duration_sec: 0.065,
            base_volume: 0.6,
        },
    );
    map.insert(
        "metal".to_string(),
        FootstepSurfaceProfile {
            frequency_hz: 420.0,
            duration_sec: 0.08,
            base_volume: 0.75,
        },
    );
    map.insert(
        "grass".to_string(),
        FootstepSurfaceProfile {
            frequency_hz: 95.0,
            duration_sec: 0.075,
            base_volume: 0.35,
        },
    );
    map.insert(
        "gravel".to_string(),
        FootstepSurfaceProfile {
            frequency_hz: 260.0,
            duration_sec: 0.07,
            base_volume: 0.55,
        },
    );
    map.insert(
        "water".to_string(),
        FootstepSurfaceProfile {
            frequency_hz: 310.0,
            duration_sec: 0.11,
            base_volume: 0.5,
        },
    );
    map
}

fn default_music_presets() -> BTreeMap<String, MusicStatePreset> {
    let mut map = BTreeMap::new();
    map.insert(
        "menu".to_string(),
        MusicStatePreset {
            state_name: "menu".to_string(),
            target_volume: 0.8,
            base_frequency_hz: 220.0,
        },
    );
    map.insert(
        "ambient".to_string(),
        MusicStatePreset {
            state_name: "ambient".to_string(),
            target_volume: 0.6,
            base_frequency_hz: 110.0,
        },
    );
    map.insert(
        "action".to_string(),
        MusicStatePreset {
            state_name: "action".to_string(),
            target_volume: 1.0,
            base_frequency_hz: 330.0,
        },
    );
    map
}

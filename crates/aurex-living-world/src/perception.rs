#![forbid(unsafe_code)]

use crate::npc::NpcRecord;
use aurex_core::{EntityUuid, FactionId};
use serde::{Deserialize, Serialize};

/// Configurable world-level rules enforcing emergent, non-omniscient, non-scripted behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmergentWorldRules {
    /// If `false` (default), NPCs never magically know player or hidden base locations.
    pub omniscient_player_knowledge: bool,
    /// If `false` (default), raids target any viable rival/settlement rather than focusing on the player.
    pub player_centric_raids: bool,
    /// If `false` (default), cleared buildings stay cleared until natural migration repopulates them.
    pub auto_respawn_cleared_buildings: bool,
    /// Allows NPCs to exchange rumors and discovered locations during social encounters.
    pub allow_rumor_sharing: bool,
    /// Allows tracking footprints and scent trails left by moving actors.
    pub enable_scent_and_tracks: bool,
}

impl Default for EmergentWorldRules {
    fn default() -> Self {
        Self {
            omniscient_player_knowledge: false,
            player_centric_raids: false,
            auto_respawn_cleared_buildings: false,
            allow_rumor_sharing: true,
            enable_scent_and_tracks: true,
        }
    }
}

/// Environmental visibility and acoustic conditions affecting sensory checks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnvironmentFactors {
    /// Normalized illumination in `[0.0, 1.0]` (`1.0` = bright daylight, `0.0` = pitch dark).
    pub ambient_light: f32,
    /// Normalized atmospheric fog in `[0.0, 1.0]` (`0.0` = clear, `1.0` = dense fog).
    pub fog_density: f32,
    /// Normalized foliage density in `[0.0, 1.0]`.
    pub vegetation_cover: f32,
    /// Background ambient sound pressure level in decibels (dB).
    pub ambient_noise_db: f32,
}

impl Default for EnvironmentFactors {
    fn default() -> Self {
        Self {
            ambient_light: 1.0,
            fog_density: 0.0,
            vegetation_cover: 0.1,
            ambient_noise_db: 28.0,
        }
    }
}

/// Discrete acoustic event propagated through the world.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundEmission {
    pub source_id: Option<EntityUuid>,
    pub position: [f32; 3],
    pub decibels: f32,
    pub tag: String,
    pub is_base_activity: bool,
    pub age_seconds: f32,
}

/// Persistent physical track or scent trail left in the world.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrailSignal {
    pub source_id: EntityUuid,
    pub position: [f32; 3],
    pub strength: f32,
    pub age_seconds: f32,
    pub tag: String,
}

/// Observable candidate passed into `PerceptionEngine`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerceivedTarget {
    pub id: EntityUuid,
    pub position: [f32; 3],
    pub is_concealed_base: bool,
    pub stealth_factor: f32,
    pub noise_db: f32,
    pub occluded_by_terrain_or_walls: bool,
    pub faction: Option<FactionId>,
}

/// Structured output of a single NPC sensory evaluation step.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PerceptionOutcome {
    pub seen_targets: Vec<EntityUuid>,
    pub heard_sounds: Vec<(Option<EntityUuid>, String, [f32; 3], f32)>,
    pub detected_trails: Vec<(EntityUuid, String, [f32; 3])>,
    pub newly_discovered_bases: Vec<EntityUuid>,
}

/// Non-omniscient sensory evaluator combining LoS cones, lighting/fog/vegetation/stealth,
/// decibel propagation, and tracks/scent trails.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PerceptionEngine {
    pub vision_half_angle_rad: f32,
    pub base_hearing_threshold_db: f32,
    pub trail_detection_radius_m: f32,
}

impl Default for PerceptionEngine {
    fn default() -> Self {
        Self {
            vision_half_angle_rad: 60.0_f32.to_radians(),
            base_hearing_threshold_db: 34.0,
            trail_detection_radius_m: 8.0,
        }
    }
}

impl PerceptionEngine {
    /// Computes effective visual detection distance in meters after light, fog, vegetation,
    /// and target stealth attenuation.
    #[must_use]
    pub fn effective_vision_range(
        &self,
        observer: &NpcRecord,
        target_stealth: f32,
        env: &EnvironmentFactors,
    ) -> f32 {
        let light_mult = 0.20 + 0.80 * env.ambient_light.clamp(0.0, 1.0);
        let fog_mult = 1.0 - 0.75 * env.fog_density.clamp(0.0, 1.0);
        let veg_mult = 1.0 - 0.55 * env.vegetation_cover.clamp(0.0, 1.0);
        let stealth_mult = 1.0 - 0.90 * target_stealth.clamp(0.0, 1.0);
        (observer.perception_vision_m * light_mult * fog_mult * veg_mult * stealth_mult).max(0.0)
    }

    /// Evaluates whether `observer` has direct unoccluded line-of-sight to `target`.
    #[must_use]
    pub fn can_see(
        &self,
        observer: &NpcRecord,
        target: &PerceivedTarget,
        env: &EnvironmentFactors,
    ) -> bool {
        if !observer.alive || target.id == observer.id || target.occluded_by_terrain_or_walls {
            return false;
        }
        let dx = target.position[0] - observer.position[0];
        let dy = target.position[1] - observer.position[1];
        let dz = target.position[2] - observer.position[2];
        let dist_sq = dx * dx + dy * dy + dz * dz;
        let max_range = self.effective_vision_range(observer, target.stealth_factor, env);
        if dist_sq > max_range * max_range {
            return false;
        }

        let horiz_sq = dx * dx + dz * dz;
        if horiz_sq <= 0.01 {
            // Directly overhead or overlapping within close range, still requires low stealth.
            return target.stealth_factor < 0.95;
        }

        let inv_len = horiz_sq.sqrt().recip();
        let dir_x = dx * inv_len;
        let dir_z = dz * inv_len;
        let fwd_x = observer.facing_yaw_rad.cos();
        let fwd_z = observer.facing_yaw_rad.sin();
        let dot = (dir_x * fwd_x + dir_z * fwd_z).clamp(-1.0, 1.0);
        dot >= self.vision_half_angle_rad.cos()
    }

    /// Evaluates whether `observer` can hear a sound source at `source_pos` with `source_db`.
    #[must_use]
    pub fn can_hear(
        &self,
        observer: &NpcRecord,
        source_pos: [f32; 3],
        source_db: f32,
        env: &EnvironmentFactors,
    ) -> Option<f32> {
        if !observer.alive || source_db <= 0.0 {
            return None;
        }
        let dx = source_pos[0] - observer.position[0];
        let dy = source_pos[1] - observer.position[1];
        let dz = source_pos[2] - observer.position[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist > observer.perception_hearing_m {
            return None;
        }
        let attenuation = 20.0 * dist.max(1.0).log10();
        let received_db = source_db - attenuation;
        let required_db = self
            .base_hearing_threshold_db
            .max(env.ambient_noise_db + 3.0);
        if received_db >= required_db {
            Some(received_db)
        } else {
            None
        }
    }

    /// Evaluates vision, hearing, and tracks/scent trails for `observer` while strictly
    /// honoring `EmergentWorldRules` (so concealed bases without LoS/noise remain undiscovered).
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_perception(
        &self,
        observer: &mut NpcRecord,
        targets: &[PerceivedTarget],
        sounds: &[SoundEmission],
        trails: &[TrailSignal],
        env: &EnvironmentFactors,
        rules: &EmergentWorldRules,
        sim_tick: u64,
    ) -> PerceptionOutcome {
        let mut outcome = PerceptionOutcome::default();
        if !observer.alive {
            return outcome;
        }

        for target in targets {
            if target.id == observer.id {
                continue;
            }
            if rules.omniscient_player_knowledge && target.is_concealed_base {
                let first_discovery = !observer.knowledge.knows_base(target.id);
                observer
                    .knowledge
                    .record_discovered_base(target.id, target.position, sim_tick);
                if first_discovery {
                    outcome.newly_discovered_bases.push(target.id);
                }
                continue;
            }

            let saw_it = self.can_see(observer, target, env);
            let heard_it = self
                .can_hear(observer, target.position, target.noise_db, env)
                .is_some();

            if saw_it {
                outcome.seen_targets.push(target.id);
            }

            if saw_it || heard_it {
                if let Some(f_id) = target.faction {
                    observer.knowledge.record_faction(f_id);
                }
                if target.is_concealed_base {
                    let first_discovery = !observer.knowledge.knows_base(target.id);
                    observer
                        .knowledge
                        .record_discovered_base(target.id, target.position, sim_tick);
                    if first_discovery {
                        outcome.newly_discovered_bases.push(target.id);
                        observer.memory.record_event(
                            sim_tick,
                            "base_discovered",
                            None,
                            Some(target.position),
                            Some(target.id),
                            format!(
                                "Discovered concealed site via {}",
                                if saw_it {
                                    "line_of_sight"
                                } else {
                                    "acoustic_clue"
                                }
                            ),
                            0.35,
                            0.90,
                        );
                    }
                } else {
                    observer.knowledge.record_entity_sighting(
                        target.id,
                        target.position,
                        sim_tick,
                        false,
                    );
                }
            }
        }

        for sound in sounds {
            if sound.source_id == Some(observer.id) {
                continue;
            }
            if let Some(received_db) = self.can_hear(observer, sound.position, sound.decibels, env)
            {
                outcome.heard_sounds.push((
                    sound.source_id,
                    sound.tag.clone(),
                    sound.position,
                    received_db,
                ));
                if sound.is_base_activity
                    && let Some(base_id) = sound.source_id
                {
                    let first_discovery = !observer.knowledge.knows_base(base_id);
                    observer
                        .knowledge
                        .record_discovered_base(base_id, sound.position, sim_tick);
                    if first_discovery {
                        outcome.newly_discovered_bases.push(base_id);
                    }
                }
                observer.memory.record_event(
                    sim_tick,
                    format!("heard:{}", sound.tag),
                    None,
                    Some(sound.position),
                    sound.source_id,
                    format!("Heard {} ({:.1} dB)", sound.tag, received_db),
                    -0.25,
                    0.55,
                );
            }
        }

        if rules.enable_scent_and_tracks {
            let max_r_sq = self.trail_detection_radius_m * self.trail_detection_radius_m;
            for trail in trails {
                if trail.source_id == observer.id
                    || trail.strength <= 0.15
                    || trail.age_seconds > 1800.0
                {
                    continue;
                }
                let dx = trail.position[0] - observer.position[0];
                let dy = trail.position[1] - observer.position[1];
                let dz = trail.position[2] - observer.position[2];
                if dx * dx + dy * dy + dz * dz <= max_r_sq {
                    outcome.detected_trails.push((
                        trail.source_id,
                        trail.tag.clone(),
                        trail.position,
                    ));
                }
            }
        }

        outcome
    }
}

#![forbid(unsafe_code)]

//! Skeletal animation, blend trees, state machines, Two-Bone IK, root motion,
//! Animation LOD, and Character Creator rig validation.

use aurex_core::{EngineError, EngineResult, SimulationLod};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneDef {
    pub name: String,
    pub parent: Option<usize>,
    pub rest_translation: [f32; 3],
    pub rest_rotation: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skeleton {
    pub name: String,
    pub bones: Vec<BoneDef>,
}

impl Skeleton {
    #[must_use]
    pub fn humanoid_default() -> Self {
        Self {
            name: "StandardHumanoid".to_string(),
            bones: vec![
                BoneDef {
                    name: "root".into(),
                    parent: None,
                    rest_translation: [0.0, 0.0, 0.0],
                    rest_rotation: [0.0, 0.0, 0.0, 1.0],
                },
                BoneDef {
                    name: "pelvis".into(),
                    parent: Some(0),
                    rest_translation: [0.0, 0.95, 0.0],
                    rest_rotation: [0.0, 0.0, 0.0, 1.0],
                },
                BoneDef {
                    name: "spine".into(),
                    parent: Some(1),
                    rest_translation: [0.0, 0.25, 0.0],
                    rest_rotation: [0.0, 0.0, 0.0, 1.0],
                },
                BoneDef {
                    name: "head".into(),
                    parent: Some(2),
                    rest_translation: [0.0, 0.45, 0.0],
                    rest_rotation: [0.0, 0.0, 0.0, 1.0],
                },
                BoneDef {
                    name: "leg_l_upper".into(),
                    parent: Some(1),
                    rest_translation: [-0.12, -0.05, 0.0],
                    rest_rotation: [0.0, 0.0, 0.0, 1.0],
                },
                BoneDef {
                    name: "leg_l_lower".into(),
                    parent: Some(4),
                    rest_translation: [0.0, -0.45, 0.0],
                    rest_rotation: [0.0, 0.0, 0.0, 1.0],
                },
                BoneDef {
                    name: "foot_l".into(),
                    parent: Some(5),
                    rest_translation: [0.0, -0.45, 0.0],
                    rest_rotation: [0.0, 0.0, 0.0, 1.0],
                },
            ],
        }
    }

    #[must_use]
    pub fn find_bone(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneKeyframe {
    pub time_secs: f32,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationEvent {
    pub time_secs: f32,
    pub event_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationClip {
    pub name: String,
    pub duration_secs: f32,
    pub looping: bool,
    pub root_motion_velocity: [f32; 3],
    pub tracks: BTreeMap<String, Vec<BoneKeyframe>>,
    pub events: Vec<AnimationEvent>,
}

impl AnimationClip {
    #[must_use]
    pub fn sample_bone(&self, bone_name: &str, time_secs: f32) -> Option<([f32; 3], [f32; 4])> {
        let keys = self.tracks.get(bone_name)?;
        if keys.is_empty() {
            return None;
        }
        let t = if self.looping && self.duration_secs > 0.0 {
            time_secs.rem_euclid(self.duration_secs)
        } else {
            time_secs.clamp(0.0, self.duration_secs)
        };
        if keys.len() == 1 || t <= keys[0].time_secs {
            return Some((keys[0].translation, keys[0].rotation));
        }
        for pair in keys.windows(2) {
            let a = &pair[0];
            let b = &pair[1];
            if t >= a.time_secs && t <= b.time_secs {
                let span = (b.time_secs - a.time_secs).max(1e-5);
                let alpha = ((t - a.time_secs) / span).clamp(0.0, 1.0);
                let pos =
                    Vec3::from_array(a.translation).lerp(Vec3::from_array(b.translation), alpha);
                let qa = Quat::from_array(a.rotation).normalize();
                let qb = Quat::from_array(b.rotation).normalize();
                let rot = qa.slerp(qb, alpha);
                return Some((pos.to_array(), rot.to_array()));
            }
        }
        keys.last().map(|k| (k.translation, k.rotation))
    }
}

/// 1D speed-based locomotion blend tree (e.g. Idle -> Walk -> Run).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlendNode1D {
    pub threshold: f32,
    pub clip_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlendTree1D {
    pub name: String,
    pub entries: Vec<BlendNode1D>,
}

impl BlendTree1D {
    #[must_use]
    pub fn weights_for(&self, parameter: f32) -> Vec<(&str, f32)> {
        if self.entries.is_empty() {
            return Vec::new();
        }
        if self.entries.len() == 1 {
            return vec![(&self.entries[0].clip_name, 1.0)];
        }
        for pair in self.entries.windows(2) {
            let a = &pair[0];
            let b = &pair[1];
            if parameter >= a.threshold && parameter <= b.threshold {
                let span = (b.threshold - a.threshold).max(1e-5);
                let w_b = ((parameter - a.threshold) / span).clamp(0.0, 1.0);
                return vec![(&a.clip_name, 1.0 - w_b), (&b.clip_name, w_b)];
            }
        }
        if parameter < self.entries[0].threshold {
            vec![(&self.entries[0].clip_name, 1.0)]
        } else if let Some(last) = self.entries.last() {
            vec![(&last.clip_name, 1.0)]
        } else {
            Vec::new()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimTransition {
    pub from_state: String,
    pub to_state: String,
    pub condition_param: String,
    pub threshold: f32,
    pub greater_than: bool,
    pub blend_secs: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationStateMachine {
    pub current_state: String,
    pub state_time_secs: f32,
    pub params: BTreeMap<String, f32>,
    pub transitions: Vec<AnimTransition>,
}

impl AnimationStateMachine {
    #[must_use]
    pub fn new(initial_state: impl Into<String>) -> Self {
        Self {
            current_state: initial_state.into(),
            state_time_secs: 0.0,
            params: BTreeMap::new(),
            transitions: Vec::new(),
        }
    }

    pub fn step(&mut self, dt_secs: f32, lod: SimulationLod) {
        let cadence_mult = match lod {
            SimulationLod::Lod0Full3D => 1.0,
            SimulationLod::Lod1Reduced => 0.5,
            SimulationLod::Lod2AbstractData | SimulationLod::Lod3GroupPool => return,
        };
        self.state_time_secs += dt_secs * cadence_mult;
        for tr in &self.transitions {
            if tr.from_state == self.current_state {
                let val = self.params.get(&tr.condition_param).copied().unwrap_or(0.0);
                let fire = if tr.greater_than {
                    val > tr.threshold
                } else {
                    val < tr.threshold
                };
                if fire {
                    self.current_state = tr.to_state.clone();
                    self.state_time_secs = 0.0;
                    break;
                }
            }
        }
    }
}

/// Analytical two-bone IK solver computing mid-joint (knee/elbow) bend position.
#[must_use]
pub fn solve_two_bone_ik(
    root: Vec3,
    target: Vec3,
    upper_len: f32,
    lower_len: f32,
    pole_hint: Vec3,
) -> (Vec3, Vec3) {
    let to_target = target - root;
    let dist = to_target
        .length()
        .clamp(0.001, (upper_len + lower_len) * 0.999);
    let dir = to_target.normalize_or_zero();
    let cos_angle = ((upper_len * upper_len + dist * dist - lower_len * lower_len)
        / (2.0 * upper_len * dist))
        .clamp(-1.0, 1.0);
    let sin_angle = (1.0 - cos_angle * cos_angle).max(0.0).sqrt();

    let bend_dir = (pole_hint - root - dir * (pole_hint - root).dot(dir))
        .try_normalize()
        .unwrap_or(Vec3::Z);
    let mid = root + dir * (upper_len * cos_angle) + bend_dir * (upper_len * sin_angle);
    let end = root + dir * dist;
    (mid, end)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EquipmentSocket {
    pub name: String,
    pub bone_name: String,
    pub offset: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterTemplate {
    pub name: String,
    pub height_m: f32,
    pub body_variation: f32,
    pub clothing_slots: BTreeMap<String, String>,
    pub hair_asset: Option<String>,
    pub sockets: Vec<EquipmentSocket>,
    pub movement_speed_walk: f32,
    pub movement_speed_run: f32,
}

impl CharacterTemplate {
    pub fn validate_against_skeleton(&self, skeleton: &Skeleton) -> EngineResult<()> {
        if skeleton.bones.is_empty() {
            return Err(EngineError::validation("Character skeleton has zero bones"));
        }
        for sock in &self.sockets {
            if skeleton.find_bone(&sock.bone_name).is_none() {
                return Err(EngineError::validation(format!(
                    "Socket '{}' references missing bone '{}'",
                    sock.name, sock.bone_name
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_clip_blend_ik_and_character_template_work() {
        let mut tracks = BTreeMap::new();
        tracks.insert(
            "pelvis".to_string(),
            vec![
                BoneKeyframe {
                    time_secs: 0.0,
                    translation: [0.0, 0.9, 0.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                },
                BoneKeyframe {
                    time_secs: 1.0,
                    translation: [0.0, 1.1, 0.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                },
            ],
        );
        let clip = AnimationClip {
            name: "Idle".into(),
            duration_secs: 1.0,
            looping: true,
            root_motion_velocity: [0.0, 0.0, 0.0],
            tracks,
            events: vec![],
        };
        let sampled = clip.sample_bone("pelvis", 0.5);
        assert!(sampled.is_some());
        if let Some((pos, _)) = sampled {
            assert!((pos[1] - 1.0).abs() < 1e-4);
        }

        let tree = BlendTree1D {
            name: "Locomotion".into(),
            entries: vec![
                BlendNode1D {
                    threshold: 0.0,
                    clip_name: "Idle".into(),
                },
                BlendNode1D {
                    threshold: 4.0,
                    clip_name: "Run".into(),
                },
            ],
        };
        let weights = tree.weights_for(2.0);
        assert_eq!(weights.len(), 2);
        assert!((weights[0].1 - 0.5).abs() < 1e-4);

        let (mid, end) =
            solve_two_bone_ik(Vec3::ZERO, Vec3::new(0.0, -0.8, 0.0), 0.5, 0.5, Vec3::Z);
        assert!((end.y + 0.8).abs() < 1e-3);
        assert!(mid.z > 0.0);

        let skel = Skeleton::humanoid_default();
        let tmpl = CharacterTemplate {
            name: "SurvivorBase".into(),
            height_m: 1.78,
            body_variation: 0.5,
            clothing_slots: BTreeMap::new(),
            hair_asset: None,
            sockets: vec![EquipmentSocket {
                name: "headgear".into(),
                bone_name: "head".into(),
                offset: [0.0, 0.1, 0.0],
            }],
            movement_speed_walk: 2.2,
            movement_speed_run: 6.0,
        };
        assert!(tmpl.validate_against_skeleton(&skel).is_ok());
    }
}

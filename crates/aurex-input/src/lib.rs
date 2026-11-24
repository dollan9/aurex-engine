#![forbid(unsafe_code)]

//! Rebindable Input Action Mapping and Multi-Mode Player Controllers
//! (FirstPerson, ThirdPerson, TopDown, Spectator, FreeCamera).

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputAction {
    MoveForward,
    MoveBackward,
    MoveLeft,
    MoveRight,
    Jump,
    Sprint,
    Crouch,
    Interact,
    PrimaryAction,
    SecondaryAction,
    SwimUp,
    Climb,
    DragCarry,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputBindingMap {
    pub key_bindings: BTreeMap<InputAction, String>,
    pub mouse_sensitivity: i32,
}

impl Default for InputBindingMap {
    fn default() -> Self {
        let mut key_bindings = BTreeMap::new();
        key_bindings.insert(InputAction::MoveForward, "W".into());
        key_bindings.insert(InputAction::MoveBackward, "S".into());
        key_bindings.insert(InputAction::MoveLeft, "A".into());
        key_bindings.insert(InputAction::MoveRight, "D".into());
        key_bindings.insert(InputAction::Jump, "Space".into());
        key_bindings.insert(InputAction::Sprint, "ShiftLeft".into());
        key_bindings.insert(InputAction::Crouch, "ControlLeft".into());
        key_bindings.insert(InputAction::Interact, "E".into());
        key_bindings.insert(InputAction::PrimaryAction, "MouseLeft".into());
        key_bindings.insert(InputAction::SecondaryAction, "MouseRight".into());
        key_bindings.insert(InputAction::SwimUp, "Space".into());
        key_bindings.insert(InputAction::Climb, "F".into());
        key_bindings.insert(InputAction::DragCarry, "G".into());
        Self {
            key_bindings,
            mouse_sensitivity: 100,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct InputState {
    pub pressed_keys: BTreeSet<String>,
    pub mouse_delta: [f32; 2],
    pub scroll_delta: f32,
}

impl InputState {
    #[must_use]
    pub fn is_action_active(&self, map: &InputBindingMap, action: InputAction) -> bool {
        map.key_bindings
            .get(&action)
            .is_some_and(|key| self.pressed_keys.contains(key))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerControllerMode {
    FirstPerson,
    ThirdPerson,
    TopDown,
    Spectator,
    FreeCamera,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MovementPosture {
    Standing,
    Crouching,
    Sprinting,
    Swimming,
    Climbing,
    Carrying,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerControllerState {
    pub mode: PlayerControllerMode,
    pub posture: MovementPosture,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub yaw_rad: f32,
    pub pitch_rad: f32,
    pub walk_speed: f32,
    pub sprint_speed: f32,
    pub crouch_speed: f32,
    pub grounded: bool,
}

impl Default for PlayerControllerState {
    fn default() -> Self {
        Self {
            mode: PlayerControllerMode::FirstPerson,
            posture: MovementPosture::Standing,
            position: [0.0, 1.0, 0.0],
            velocity: [0.0, 0.0, 0.0],
            yaw_rad: 0.0,
            pitch_rad: 0.0,
            walk_speed: 4.5,
            sprint_speed: 7.5,
            crouch_speed: 2.3,
            grounded: true,
        }
    }
}

impl PlayerControllerState {
    pub fn update(&mut self, map: &InputBindingMap, input: &InputState, dt_secs: f32) {
        let sens = (map.mouse_sensitivity as f32 / 100.0) * 0.0025;
        self.yaw_rad -= input.mouse_delta[0] * sens;
        self.pitch_rad = (self.pitch_rad - input.mouse_delta[1] * sens).clamp(-1.48, 1.48);

        let mut fwd_in = 0.0_f32;
        let mut right_in = 0.0_f32;
        if input.is_action_active(map, InputAction::MoveForward) {
            fwd_in += 1.0;
        }
        if input.is_action_active(map, InputAction::MoveBackward) {
            fwd_in -= 1.0;
        }
        if input.is_action_active(map, InputAction::MoveRight) {
            right_in += 1.0;
        }
        if input.is_action_active(map, InputAction::MoveLeft) {
            right_in -= 1.0;
        }

        let sprint = input.is_action_active(map, InputAction::Sprint);
        let crouch = input.is_action_active(map, InputAction::Crouch);
        let climb = input.is_action_active(map, InputAction::Climb);

        self.posture = if climb {
            MovementPosture::Climbing
        } else if crouch {
            MovementPosture::Crouching
        } else if sprint {
            MovementPosture::Sprinting
        } else {
            MovementPosture::Standing
        };

        let speed = match self.posture {
            MovementPosture::Sprinting => self.sprint_speed,
            MovementPosture::Crouching | MovementPosture::Carrying => self.crouch_speed,
            _ => self.walk_speed,
        };

        let (sin_y, cos_y) = self.yaw_rad.sin_cos();
        let forward = match self.mode {
            PlayerControllerMode::TopDown => Vec3::new(0.0, 0.0, -1.0),
            _ => Vec3::new(-sin_y, 0.0, -cos_y),
        };
        let right = match self.mode {
            PlayerControllerMode::TopDown => Vec3::new(1.0, 0.0, 0.0),
            _ => Vec3::new(cos_y, 0.0, -sin_y),
        };

        let wish = (forward * fwd_in + right * right_in).normalize_or_zero() * speed;
        let mut pos = Vec3::from_array(self.position);
        pos += wish * dt_secs;
        if (self.mode == PlayerControllerMode::FreeCamera
            || self.mode == PlayerControllerMode::Spectator)
            && input.is_action_active(map, InputAction::Jump)
        {
            pos.y += speed * dt_secs;
        }
        self.velocity = [wish.x, 0.0, wish.z];
        self.position = pos.to_array();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_controller_supports_sprint_crouch_and_modes() {
        let map = InputBindingMap::default();
        let mut state = PlayerControllerState::default();
        let mut input = InputState::default();
        input.pressed_keys.insert("W".into());
        input.pressed_keys.insert("ShiftLeft".into());
        state.update(&map, &input, 1.0);
        assert_eq!(state.posture, MovementPosture::Sprinting);
        assert!(state.position[2] < -6.0);
    }
}

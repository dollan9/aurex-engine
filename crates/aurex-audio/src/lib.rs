#![forbid(unsafe_code)]

//! Spatial audio mixer and rodio playback engine for Aurex Engine.
//!
//! Supports bus-based mixing with automatic dialogue ducking, 3D distance and
//! occlusion attenuation, data-driven footstep surface mapping, adaptive music
//! states, and clean virtual headless execution when no hardware sink exists.

pub mod engine;
pub mod types;

pub use engine::AudioEngine;
pub use types::{
    AudioBus, AudioMixerState, FootstepEvent, FootstepSurfaceProfile, MusicStatePreset,
    SpatialEmitterConfig,
};

#![forbid(unsafe_code)]

use aurex_audio::{
    AudioBus, AudioEngine, AudioMixerState, FootstepSurfaceProfile, SpatialEmitterConfig,
};

#[test]
fn headless_initialization_and_playback() {
    let mut audio = AudioEngine::new(true);
    assert!(audio.is_headless());

    audio.set_listener([0.0, 1.7, 0.0], [0.0, 0.0, -1.0]);
    let tone_id = audio.play_tone_or_buffer(440.0, 0.1, None, 48_000, AudioBus::SFX, 0.8);
    assert!(tone_id > 0);

    let pcm = [0.0_f32, 0.25, 0.5, 0.25, 0.0, -0.25];
    let buf_id = audio.play_tone_or_buffer(0.0, 0.0, Some(&pcm), 44_100, AudioBus::Ambient, 0.5);
    assert!(buf_id > tone_id);

    let emitter_id = audio.register_spatial_emitter(SpatialEmitterConfig {
        position: [3.0, 1.7, -4.0],
        max_distance_m: 25.0,
        ..SpatialEmitterConfig::default()
    });
    assert_eq!(audio.emitter_count(), 1);
    assert!(audio.update_spatial_emitter_position(emitter_id, [4.0, 1.7, -4.0]));
    assert!(audio.remove_spatial_emitter(emitter_id));
    assert_eq!(audio.emitter_count(), 0);

    audio.set_music_state("action");
    assert_eq!(audio.music_state(), "action");
}

#[test]
fn spatial_distance_occlusion_and_pan_attenuation() {
    let listener_pos = [0.0, 0.0, 0.0];
    let listener_fwd = [0.0, 0.0, -1.0];

    let (near_gain, near_pan) = AudioEngine::compute_attenuation_and_pan(
        listener_pos,
        listener_fwd,
        [0.0, 0.0, -2.0],
        20.0,
        false,
    );
    let (mid_gain, _) = AudioEngine::compute_attenuation_and_pan(
        listener_pos,
        listener_fwd,
        [0.0, 0.0, -10.0],
        20.0,
        false,
    );
    let (far_gain, _) = AudioEngine::compute_attenuation_and_pan(
        listener_pos,
        listener_fwd,
        [0.0, 0.0, -25.0],
        20.0,
        false,
    );
    let (occluded_gain, _) = AudioEngine::compute_attenuation_and_pan(
        listener_pos,
        listener_fwd,
        [0.0, 0.0, -2.0],
        20.0,
        true,
    );

    assert!(near_gain > mid_gain);
    assert!(mid_gain > far_gain);
    assert_eq!(far_gain, 0.0);
    assert!(near_pan.abs() < 1e-4);
    assert!(occluded_gain < near_gain);
    assert!((occluded_gain - near_gain * 0.35).abs() < 1e-5);

    let (_, right_pan) = AudioEngine::compute_attenuation_and_pan(
        listener_pos,
        listener_fwd,
        [5.0, 0.0, 0.0],
        20.0,
        false,
    );
    let (_, left_pan) = AudioEngine::compute_attenuation_and_pan(
        listener_pos,
        listener_fwd,
        [-5.0, 0.0, 0.0],
        20.0,
        false,
    );
    assert!((right_pan - 1.0).abs() < 1e-4);
    assert!((left_pan + 1.0).abs() < 1e-4);
}

#[test]
fn dialogue_ducking_math_applies_minus_20_db_to_music() {
    let mut mixer = AudioMixerState::default();
    assert_eq!(mixer.ducking_db, -20.0);
    assert!((mixer.effective_bus_gain(AudioBus::Music) - 1.0).abs() < 1e-6);

    mixer.dialogue_active = true;
    let ducked_music = mixer.effective_bus_gain(AudioBus::Music);
    assert!(
        (ducked_music - 0.1).abs() < 1e-5,
        "expected -20 dB ducking (0.1 linear), got {ducked_music}"
    );
    assert!((mixer.effective_bus_gain(AudioBus::Dialogue) - 1.0).abs() < 1e-6);
    assert!((mixer.effective_bus_gain(AudioBus::SFX) - 1.0).abs() < 1e-6);

    mixer.set_bus_muted(AudioBus::Master, true);
    assert_eq!(mixer.effective_bus_gain(AudioBus::Dialogue), 0.0);
}

#[test]
fn footstep_surface_mapping() {
    let mut audio = AudioEngine::new(true);
    audio.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);

    audio.trigger_footstep("metal", [0.0, 0.0, -1.0]);
    let metal_event = audio.last_footstep().cloned();
    assert!(metal_event.is_some());

    audio.trigger_footstep("grass", [0.0, 0.0, -1.0]);
    let grass_event = audio.last_footstep().cloned();
    assert!(grass_event.is_some());

    if let (Some(metal), Some(grass)) = (metal_event, grass_event) {
        assert_eq!(metal.surface, "metal");
        assert_eq!(grass.surface, "grass");
        assert!(metal.frequency_hz > grass.frequency_hz);
        assert!(metal.gain > grass.gain);
    }

    audio.register_surface_profile(
        "sand",
        FootstepSurfaceProfile {
            frequency_hz: 115.0,
            duration_sec: 0.09,
            base_volume: 0.42,
        },
    );
    audio.trigger_footstep("Sand", [0.0, 0.0, -2.0]);
    if let Some(sand) = audio.last_footstep() {
        assert_eq!(sand.surface, "sand");
        assert!((sand.frequency_hz - 115.0).abs() < 1e-4);
    }
}

#![forbid(unsafe_code)]

use aurex_core::{PerformanceBudgetConfig, RenderingProfile};
use aurex_profiler::{
    AdaptationAction, AdaptiveControllerConfig, AdaptivePerformanceController, FrameMetricsSummary,
    FrameSample, MAX_FRAME_SAMPLES, ProfilerRecorder,
};

fn sample_with_ms(frame_ms: f32) -> FrameSample {
    FrameSample {
        frame_ms,
        render_ms: frame_ms * 0.5,
        physics_ms: frame_ms * 0.2,
        simulation_ms: frame_ms * 0.2,
        navigation_ms: frame_ms * 0.05,
        streaming_ms: frame_ms * 0.03,
        save_ms: frame_ms * 0.02,
        draw_calls: 120,
        triangles: 45_000,
        active_entities: 32,
        background_entities: 500,
        physics_bodies: 24,
        loaded_chunks: 9,
        event_queue_len: 3,
    }
}

#[test]
fn empty_profiler_summary_returns_strict_zeros() {
    let recorder = ProfilerRecorder::new();
    let summary = recorder.summarize();

    assert_eq!(summary.sample_count, 0);
    assert_eq!(summary.fps_avg, 0.0);
    assert_eq!(summary.fps_one_percent_low, 0.0);
    assert_eq!(summary.frame_ms_avg, 0.0);
    assert_eq!(summary.frame_ms_p95, 0.0);
    assert_eq!(summary.frame_ms_p99, 0.0);
    assert_eq!(summary, FrameMetricsSummary::default());
}

#[test]
fn percentile_math_and_ring_buffer_eviction_are_accurate() {
    let mut recorder = ProfilerRecorder::new();

    // Record 100 samples with frame times 1.0 ms ..= 100.0 ms.
    for ms in 1..=100 {
        recorder.record_frame(sample_with_ms(ms as f32));
    }

    let summary = recorder.summarize();
    assert_eq!(summary.sample_count, 100);
    // Average of 1..=100 is 50.5 ms -> FPS = 1000 / 50.5.
    assert!((summary.frame_ms_avg - 50.5).abs() < 1e-4);
    assert!((summary.fps_avg - (1000.0 / 50.5)).abs() < 1e-3);
    // Nearest-rank P95 of 1..=100 is 95.0 ms; P99 is 99.0 ms.
    assert!((summary.frame_ms_p95 - 95.0).abs() < 1e-4);
    assert!((summary.frame_ms_p99 - 99.0).abs() < 1e-4);
    // Slowest 1% of 100 frames is the slowest 1 frame (100.0 ms) -> 10.0 FPS.
    assert!((summary.fps_one_percent_low - 10.0).abs() < 1e-4);

    // Overflow the 1024-sample ring buffer and verify older frames are evicted.
    recorder.clear();
    for _ in 0..500 {
        recorder.record_frame(sample_with_ms(50.0));
    }
    for _ in 0..MAX_FRAME_SAMPLES {
        recorder.record_frame(sample_with_ms(10.0));
    }

    let bounded = recorder.summarize();
    assert_eq!(bounded.sample_count, MAX_FRAME_SAMPLES);
    assert!((bounded.frame_ms_avg - 10.0).abs() < 1e-4);
    assert!((bounded.fps_avg - 100.0).abs() < 1e-3);
    assert!((bounded.fps_one_percent_low - 100.0).abs() < 1e-3);
}

#[test]
fn sysinfo_telemetry_polls_real_metrics_and_rate_limits() {
    let mut recorder = ProfilerRecorder::new();

    let first = recorder.refresh_system_telemetry().clone();
    assert!(first.ram_total_mb > 0);
    assert!(first.ram_used_mb > 0);
    assert!(first.thread_count >= 1);
    assert!(first.cpu_usage_percent.is_finite());
    assert_eq!(recorder.telemetry_poll_count(), 1);

    // Immediate second call within 500ms must be rate-limited.
    let second = recorder.refresh_system_telemetry().clone();
    assert_eq!(recorder.telemetry_poll_count(), 1);
    assert_eq!(first.ram_total_mb, second.ram_total_mb);

    // latest_system_telemetry returns cached telemetry without polling.
    assert_eq!(
        recorder.latest_system_telemetry().ram_total_mb,
        first.ram_total_mb
    );
}

#[test]
fn adaptive_performance_controller_steps_down_when_over_budget() {
    let mut recorder = ProfilerRecorder::new();
    for _ in 0..30 {
        // 28.0 ms frame time is well above a 60 FPS (16.67 ms) budget.
        recorder.record_frame(sample_with_ms(28.0));
    }
    let over_budget_summary = recorder.summarize();

    let mut controller = AdaptivePerformanceController::with_config(AdaptiveControllerConfig {
        min_samples: 10,
        downgrade_windows: 3,
        upgrade_windows: 4,
        over_budget_ratio: 1.05,
        under_budget_ratio: 0.70,
        max_profile: RenderingProfile::Ultra,
    });

    let mut profile = RenderingProfile::High;
    let mut budgets = PerformanceBudgetConfig::default();
    let initial_upload_cap = budgets.max_gpu_upload_bytes_per_frame;

    // First two sustained windows accumulate pressure without thrashing immediately.
    assert_eq!(
        controller.evaluate(&over_budget_summary, &mut profile, &mut budgets),
        AdaptationAction::Unchanged
    );
    assert_eq!(
        controller.evaluate(&over_budget_summary, &mut profile, &mut budgets),
        AdaptationAction::Unchanged
    );
    // Third consecutive window steps down High -> Balanced.
    assert_eq!(
        controller.evaluate(&over_budget_summary, &mut profile, &mut budgets),
        AdaptationAction::SteppedDown {
            from: RenderingProfile::High,
            to: RenderingProfile::Balanced,
        }
    );
    assert_eq!(profile, RenderingProfile::Balanced);
    assert_eq!(budgets.max_gpu_upload_bytes_per_frame, initial_upload_cap);

    // Three more over-budget windows step down Balanced -> LowSpec and tighten budgets.
    for _ in 0..2 {
        assert_eq!(
            controller.evaluate(&over_budget_summary, &mut profile, &mut budgets),
            AdaptationAction::Unchanged
        );
    }
    assert_eq!(
        controller.evaluate(&over_budget_summary, &mut profile, &mut budgets),
        AdaptationAction::SteppedDown {
            from: RenderingProfile::Balanced,
            to: RenderingProfile::LowSpec,
        }
    );
    assert_eq!(profile, RenderingProfile::LowSpec);
    assert!(budgets.max_gpu_upload_bytes_per_frame < initial_upload_cap);
    assert!(budgets.max_physics_bodies_active < 4096);

    // Headless profile must never be auto-adjusted.
    let mut headless = RenderingProfile::Headless;
    for _ in 0..5 {
        assert_eq!(
            controller.evaluate(&over_budget_summary, &mut headless, &mut budgets),
            AdaptationAction::Unchanged
        );
    }
    assert_eq!(headless, RenderingProfile::Headless);
}

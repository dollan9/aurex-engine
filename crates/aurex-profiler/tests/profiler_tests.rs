#![forbid(unsafe_code)]

use aurex_core::{PerformanceBudgetConfig, RenderingProfile};
use aurex_profiler::{
    AdaptationAction, AdaptiveControllerConfig, AdaptivePerformanceController, FrameMetricsSummary,
    FrameSample, MAX_FRAME_SAMPLES, ProfilerRecorder, SystemTelemetry, TelemetryWorker,
};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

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

struct DropSignal(Arc<AtomicBool>);

impl Drop for DropSignal {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

struct Gate {
    open: Mutex<bool>,
    condvar: Condvar,
}

impl Gate {
    fn new() -> Self {
        Self {
            open: Mutex::new(false),
            condvar: Condvar::new(),
        }
    }

    fn wait(&self) {
        let mut open = match self.open.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        while !*open {
            open = match self.condvar.wait(open) {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
        }
    }

    fn release(&self) {
        let mut open = match self.open.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        *open = true;
        self.condvar.notify_all();
    }
}

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn profiler_and_worker_are_send_and_sync() {
    assert_send_sync::<ProfilerRecorder>();
    assert_send_sync::<TelemetryWorker>();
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
fn refresh_system_telemetry_is_non_blocking_under_slow_worker_polls() {
    let caller_tid = thread::current().id();
    let entered_gate = Arc::new(Gate::new());
    let release_gate = Arc::new(Gate::new());
    let poll_invocations = Arc::new(AtomicUsize::new(0));
    let ran_on_background_thread = Arc::new(AtomicBool::new(false));
    let worker_name_matched = Arc::new(AtomicBool::new(false));

    let entered_clone = Arc::clone(&entered_gate);
    let release_clone = Arc::clone(&release_gate);
    let invocations_clone = Arc::clone(&poll_invocations);
    let bg_clone = Arc::clone(&ran_on_background_thread);
    let name_clone = Arc::clone(&worker_name_matched);

    let worker = TelemetryWorker::with_collector(move || {
        bg_clone.store(thread::current().id() != caller_tid, Ordering::Release);
        name_clone.store(
            thread::current().name() == Some("aurex-telemetry"),
            Ordering::Release,
        );
        let n = invocations_clone.fetch_add(1, Ordering::AcqRel) + 1;
        entered_clone.release();
        release_clone.wait();
        SystemTelemetry {
            cpu_usage_percent: 25.5,
            ram_used_mb: 4_096,
            ram_total_mb: 16_384,
            process_rss_mb: 256,
            gpu_name: Some("Mock RTX 3080".to_string()),
            gpu_util_percent: Some(33.0),
            vram_used_mb: Some(1_024 * n as u64),
            vram_total_mb: Some(10_240),
            thread_count: 8,
        }
    });

    let mut recorder =
        ProfilerRecorder::with_telemetry_worker(MAX_FRAME_SAMPLES, Duration::from_secs(60), worker);

    // First refresh wakes the worker and returns immediately while the worker blocks on `release_gate`.
    let start = Instant::now();
    let initial = recorder.refresh_system_telemetry().clone();
    assert_eq!(initial, SystemTelemetry::default());

    // Wait until the worker is definitely blocked inside the slow poll.
    entered_gate.wait();

    // 1,000 repeated calls must return immediately without blocking on the slow worker poll.
    let burst_start = Instant::now();
    for _ in 0..1_000 {
        let snap = recorder.refresh_system_telemetry();
        assert_eq!(snap.ram_total_mb, 0);
    }
    let burst_elapsed = burst_start.elapsed();
    assert!(
        burst_elapsed < Duration::from_millis(50),
        "1,000 refresh_system_telemetry calls took {:?}; expected non-blocking (< 50 ms)",
        burst_elapsed
    );
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(recorder.telemetry_poll_count(), 0);

    // Release the slow worker poll and verify the snapshot updates cleanly.
    release_gate.release();
    let updated = recorder
        .wait_for_telemetry_poll(1, Duration::from_secs(2))
        .cloned();
    assert!(updated.is_some());
    if let Some(snap) = updated {
        assert_eq!(snap.ram_total_mb, 16_384);
        assert_eq!(snap.gpu_name.as_deref(), Some("Mock RTX 3080"));
        assert_eq!(snap.vram_used_mb, Some(1_024));
    }
    assert_eq!(recorder.telemetry_poll_count(), 1);
    assert_eq!(poll_invocations.load(Ordering::Acquire), 1);
    assert!(ran_on_background_thread.load(Ordering::Acquire));
    assert!(worker_name_matched.load(Ordering::Acquire));
    assert_eq!(recorder.latest_system_telemetry().ram_total_mb, 16_384);
}

#[test]
fn telemetry_worker_publishes_updates_and_throttles_refresh_rate() {
    let poll_counter = Arc::new(AtomicUsize::new(0));
    let counter_clone = Arc::clone(&poll_counter);

    let worker = TelemetryWorker::with_collector(move || {
        let count = counter_clone.fetch_add(1, Ordering::AcqRel) + 1;
        SystemTelemetry {
            cpu_usage_percent: count as f32 * 10.0,
            ram_used_mb: 2_048 + count as u64,
            ram_total_mb: 16_384,
            process_rss_mb: 128 + count as u64,
            gpu_name: Some("Mock GPU".to_string()),
            gpu_util_percent: Some(count as f32),
            vram_used_mb: Some(512 * count as u64),
            vram_total_mb: Some(10_240),
            thread_count: 4,
        }
    });

    let interval = Duration::from_millis(40);
    let mut recorder = ProfilerRecorder::with_telemetry_worker(MAX_FRAME_SAMPLES, interval, worker);

    // Trigger poll #1 and wait for worker completion.
    let _ = recorder.refresh_system_telemetry();
    let first = recorder
        .wait_for_telemetry_poll(1, Duration::from_secs(2))
        .cloned();
    assert!(first.is_some());
    if let Some(snap) = first {
        assert_eq!(snap.ram_used_mb, 2_049);
        assert_eq!(snap.vram_used_mb, Some(512));
    }
    assert_eq!(recorder.telemetry_poll_count(), 1);

    // Immediate repeated calls within `interval` must stay rate-limited.
    for _ in 0..25 {
        let snap = recorder.refresh_system_telemetry();
        assert_eq!(snap.ram_used_mb, 2_049);
    }
    assert_eq!(poll_counter.load(Ordering::Acquire), 1);

    // After `interval` elapses, next refresh wakes the worker for poll #2.
    thread::sleep(interval + Duration::from_millis(15));
    let _ = recorder.refresh_system_telemetry();
    let second = recorder
        .wait_for_telemetry_poll(2, Duration::from_secs(2))
        .cloned();
    assert!(second.is_some());
    if let Some(snap) = second {
        assert_eq!(snap.ram_used_mb, 2_050);
        assert_eq!(snap.vram_used_mb, Some(1_024));
    }
    assert_eq!(recorder.telemetry_poll_count(), 2);
    assert_eq!(recorder.latest_system_telemetry().ram_used_mb, 2_050);
}

#[test]
fn telemetry_generation_wait_rejects_unrepresentable_deadline() {
    let worker = TelemetryWorker::with_collector(SystemTelemetry::default);
    assert!(!worker.wait_for_generation(1, Duration::MAX));
}

#[test]
fn dropping_profiler_terminates_idle_and_active_background_threads_cleanly() {
    // 1. Idle worker (never polled): Drop must wake and join immediately without leaking.
    let idle_exited = Arc::new(AtomicBool::new(false));
    let idle_signal = DropSignal(Arc::clone(&idle_exited));
    let idle_worker = TelemetryWorker::with_collector(move || {
        let _keep_alive = &idle_signal;
        SystemTelemetry::default()
    });
    let idle_recorder = ProfilerRecorder::with_telemetry_worker(
        MAX_FRAME_SAMPLES,
        Duration::from_millis(500),
        idle_worker,
    );
    assert!(idle_recorder.is_telemetry_worker_running());
    drop(idle_recorder);
    assert!(
        idle_exited.load(Ordering::Acquire),
        "idle background telemetry thread did not terminate on Drop"
    );

    // 2. Active worker (polled and then dropped): Drop must join cleanly.
    let active_exited = Arc::new(AtomicBool::new(false));
    let active_signal = DropSignal(Arc::clone(&active_exited));
    let active_worker = TelemetryWorker::with_collector(move || {
        let _keep_alive = &active_signal;
        SystemTelemetry {
            ram_total_mb: 8_192,
            ram_used_mb: 1_024,
            thread_count: 2,
            ..SystemTelemetry::default()
        }
    });
    let mut active_recorder = ProfilerRecorder::with_telemetry_worker(
        MAX_FRAME_SAMPLES,
        Duration::from_millis(500),
        active_worker,
    );
    let _ = active_recorder.refresh_system_telemetry();
    let waited = active_recorder.wait_for_telemetry_poll(1, Duration::from_secs(2));
    assert!(waited.is_some());
    assert!(active_recorder.is_telemetry_worker_running());
    drop(active_recorder);
    assert!(
        active_exited.load(Ordering::Acquire),
        "active background telemetry thread did not terminate on Drop"
    );
}

#[test]
fn sysinfo_telemetry_polls_real_metrics_in_background_and_rate_limits() {
    let mut recorder = ProfilerRecorder::new();

    // First call returns immediately and wakes the real background telemetry worker.
    let first_call_start = Instant::now();
    let _ = recorder.refresh_system_telemetry();
    assert!(
        first_call_start.elapsed() < Duration::from_millis(50),
        "refresh_system_telemetry blocked on the caller thread"
    );

    // Wait for the background worker to finish its initial OS/GPU poll.
    let first = recorder
        .wait_for_telemetry_poll(1, Duration::from_secs(5))
        .cloned();
    assert!(first.is_some());
    if let Some(first_snap) = first {
        assert!(first_snap.ram_total_mb > 0);
        assert!(first_snap.ram_used_mb > 0);
        assert!(first_snap.thread_count >= 1);
        assert!(first_snap.cpu_usage_percent.is_finite());
        assert_eq!(recorder.telemetry_poll_count(), 1);

        // Immediate second call within 500ms must be rate-limited and return the cached snapshot.
        let second = recorder.refresh_system_telemetry().clone();
        assert_eq!(recorder.telemetry_poll_count(), 1);
        assert_eq!(first_snap.ram_total_mb, second.ram_total_mb);

        // latest_system_telemetry returns cached telemetry without polling.
        assert_eq!(
            recorder.latest_system_telemetry().ram_total_mb,
            first_snap.ram_total_mb
        );
    }

    #[cfg(target_os = "linux")]
    {
        let rss_mb = ProfilerRecorder::poll_process_rss_now();
        assert!(rss_mb.is_some_and(|mb| mb > 0));
    }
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

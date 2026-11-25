#![forbid(unsafe_code)]

//! Real-time frame profiling, honest summary statistics, non-blocking background hardware
//! telemetry, and adaptive rendering/budget scaling.

pub mod adaptive;
pub mod metrics;
pub mod recorder;
pub mod telemetry;

pub use adaptive::{AdaptationAction, AdaptiveControllerConfig, AdaptivePerformanceController};
pub use metrics::{FrameMetricsSummary, FrameSample};
pub use recorder::{DEFAULT_TELEMETRY_POLL_INTERVAL_MS, MAX_FRAME_SAMPLES, ProfilerRecorder};
pub use telemetry::{SystemTelemetry, TelemetryWorker, poll_process_rss_mb_now};

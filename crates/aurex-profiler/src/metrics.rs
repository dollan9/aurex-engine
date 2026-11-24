#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Per-frame timing and workload snapshot recorded by the engine loop.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameSample {
    pub frame_ms: f32,
    pub render_ms: f32,
    pub physics_ms: f32,
    pub simulation_ms: f32,
    pub navigation_ms: f32,
    pub streaming_ms: f32,
    pub save_ms: f32,
    pub draw_calls: u32,
    pub triangles: u64,
    pub active_entities: usize,
    pub background_entities: usize,
    pub physics_bodies: usize,
    pub loaded_chunks: usize,
    pub event_queue_len: usize,
}

/// Aggregated frame-time statistics computed strictly from recorded samples.
///
/// When `sample_count == 0`, every floating-point metric is strictly `0.0`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameMetricsSummary {
    pub sample_count: usize,
    pub fps_avg: f32,
    pub fps_one_percent_low: f32,
    pub frame_ms_avg: f32,
    pub frame_ms_p95: f32,
    pub frame_ms_p99: f32,
}

impl FrameMetricsSummary {
    /// Compute summary metrics from a slice of `FrameSample` entries.
    ///
    /// Uses nearest-rank percentiles for `frame_ms_p95` and `frame_ms_p99`, and computes
    /// `fps_one_percent_low` from the mean frame time of the slowest `ceil(0.01 * N)` frames.
    #[must_use]
    pub fn from_samples<'a>(samples: impl IntoIterator<Item = &'a FrameSample>) -> Self {
        let mut frame_times: Vec<f32> = samples
            .into_iter()
            .map(|s| s.frame_ms)
            .filter(|ms| ms.is_finite() && *ms >= 0.0)
            .collect();

        let sample_count = frame_times.len();
        if sample_count == 0 {
            return Self::default();
        }

        let sum_ms: f64 = frame_times.iter().map(|ms| f64::from(*ms)).sum();
        let frame_ms_avg = (sum_ms / sample_count as f64) as f32;
        let fps_avg = if frame_ms_avg > 0.0 {
            1000.0 / frame_ms_avg
        } else {
            0.0
        };

        frame_times.sort_by(f32::total_cmp);

        let frame_ms_p95 = nearest_rank_percentile(&frame_times, 0.95);
        let frame_ms_p99 = nearest_rank_percentile(&frame_times, 0.99);

        let slowest_count = ((sample_count as f64) * 0.01).ceil() as usize;
        let slowest_count = slowest_count.clamp(1, sample_count);
        let slow_slice = &frame_times[sample_count - slowest_count..];
        let slow_sum: f64 = slow_slice.iter().map(|ms| f64::from(*ms)).sum();
        let slow_avg_ms = (slow_sum / slowest_count as f64) as f32;
        let fps_one_percent_low = if slow_avg_ms > 0.0 {
            1000.0 / slow_avg_ms
        } else {
            0.0
        };

        Self {
            sample_count,
            fps_avg,
            fps_one_percent_low,
            frame_ms_avg,
            frame_ms_p95,
            frame_ms_p99,
        }
    }
}

fn nearest_rank_percentile(sorted: &[f32], quantile: f64) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let q = quantile.clamp(0.0, 1.0);
    let rank = (q * sorted.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[index]
}

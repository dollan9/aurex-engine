#![forbid(unsafe_code)]

use crate::metrics::{FrameMetricsSummary, FrameSample};
use crate::telemetry::{SystemTelemetry, TelemetryWorker, poll_process_rss_mb_now};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const MAX_FRAME_SAMPLES: usize = 1024;
pub const DEFAULT_TELEMETRY_POLL_INTERVAL_MS: u64 = 500;

/// Bounded ring-buffer profiler recording frame samples and non-blocking background system telemetry.
pub struct ProfilerRecorder {
    samples: VecDeque<FrameSample>,
    max_samples: usize,
    telemetry_worker: TelemetryWorker,
    cached_telemetry: SystemTelemetry,
    cached_generation: u64,
    last_telemetry_request: Option<Instant>,
    min_poll_interval: Duration,
}

impl Default for ProfilerRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl ProfilerRecorder {
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity_and_interval(
            MAX_FRAME_SAMPLES,
            Duration::from_millis(DEFAULT_TELEMETRY_POLL_INTERVAL_MS),
        )
    }

    #[must_use]
    pub fn with_capacity_and_interval(max_samples: usize, min_poll_interval: Duration) -> Self {
        Self::with_telemetry_worker(max_samples, min_poll_interval, TelemetryWorker::new())
    }

    /// Construct a profiler wired to an explicit [`TelemetryWorker`] (e.g. for deterministic tests).
    #[must_use]
    pub fn with_telemetry_worker(
        max_samples: usize,
        min_poll_interval: Duration,
        telemetry_worker: TelemetryWorker,
    ) -> Self {
        let (cached_generation, cached_telemetry) = telemetry_worker.read_snapshot();
        Self {
            samples: VecDeque::with_capacity(max_samples.max(1)),
            max_samples: max_samples.max(1),
            telemetry_worker,
            cached_telemetry,
            cached_generation,
            last_telemetry_request: None,
            min_poll_interval,
        }
    }

    /// Push a new frame sample into the bounded ring buffer (evicting oldest beyond 1024).
    pub fn record_frame(&mut self, sample: FrameSample) {
        if self.samples.len() >= self.max_samples {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// Compute real statistics over currently buffered frame samples (returns zeros when empty).
    #[must_use]
    pub fn summarize(&self) -> FrameMetricsSummary {
        FrameMetricsSummary::from_samples(self.samples.iter())
    }

    /// Return the most recently cached hardware telemetry without polling OS APIs or waking the worker.
    #[must_use]
    pub fn latest_system_telemetry(&self) -> &SystemTelemetry {
        &self.cached_telemetry
    }

    /// Return the latest cached hardware telemetry immediately and wake the background telemetry
    /// worker if at least `min_poll_interval` (default 500ms) has elapsed since the previous wake.
    ///
    /// Never blocks on `sysinfo` or spawns `nvidia-smi` on the caller thread.
    pub fn refresh_system_telemetry(&mut self) -> &SystemTelemetry {
        self.sync_cached_telemetry_nonblocking();

        let should_wake = match self.last_telemetry_request {
            None => true,
            Some(last) => last.elapsed() >= self.min_poll_interval,
        };
        if should_wake {
            self.last_telemetry_request = Some(Instant::now());
            self.telemetry_worker.request_refresh();
        }

        &self.cached_telemetry
    }

    /// Wait up to `timeout` until at least `min_poll_count` background telemetry polls have
    /// completed, syncing the latest snapshot into this recorder.
    ///
    /// Interactive UI/render callers should use [`Self::refresh_system_telemetry`] instead.
    pub fn wait_for_telemetry_poll(
        &mut self,
        min_poll_count: u64,
        timeout: Duration,
    ) -> Option<&SystemTelemetry> {
        if self
            .telemetry_worker
            .wait_for_generation(min_poll_count, timeout)
        {
            self.sync_cached_telemetry_blocking();
            Some(&self.cached_telemetry)
        } else {
            None
        }
    }

    /// Fast direct process RSS read in MiB (`/proc/self/status` on Linux) without spawning
    /// subprocesses or refreshing full `sysinfo` tables.
    #[must_use]
    pub fn poll_process_rss_now() -> Option<u64> {
        poll_process_rss_mb_now()
    }

    #[must_use]
    pub fn samples(&self) -> &VecDeque<FrameSample> {
        &self.samples
    }

    #[must_use]
    pub fn latest_frame(&self) -> Option<&FrameSample> {
        self.samples.back()
    }

    /// Return the total number of completed background telemetry polls.
    #[must_use]
    pub fn telemetry_poll_count(&self) -> u64 {
        self.telemetry_worker.completed_polls()
    }

    /// Return `true` while the background telemetry worker thread is running.
    #[must_use]
    pub fn is_telemetry_worker_running(&self) -> bool {
        self.telemetry_worker.is_running()
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    fn sync_cached_telemetry_nonblocking(&mut self) {
        let latest_gen = self.telemetry_worker.snapshot_generation();
        if latest_gen != self.cached_generation
            && let Some((published_gen, snapshot)) = self.telemetry_worker.try_read_snapshot()
        {
            self.cached_telemetry = snapshot;
            self.cached_generation = published_gen;
        }
    }

    fn sync_cached_telemetry_blocking(&mut self) {
        let (published_gen, snapshot) = self.telemetry_worker.read_snapshot();
        self.cached_telemetry = snapshot;
        self.cached_generation = published_gen;
    }
}

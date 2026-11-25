#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, RwLock, RwLockWriteGuard, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System,
};

const BYTES_PER_MIB: u64 = 1024 * 1024;
const TELEMETRY_THREAD_NAME: &str = "aurex-telemetry";
const NVIDIA_SMI_TIMEOUT: Duration = Duration::from_secs(2);

/// Live host and process hardware telemetry gathered via `sysinfo` and optional `nvidia-smi`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SystemTelemetry {
    pub cpu_usage_percent: f32,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub process_rss_mb: u64,
    pub gpu_name: Option<String>,
    pub gpu_util_percent: Option<f32>,
    pub vram_used_mb: Option<u64>,
    pub vram_total_mb: Option<u64>,
    pub thread_count: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct NvidiaGpuStats {
    pub name: Option<String>,
    pub util_percent: Option<f32>,
    pub vram_used_mb: Option<u64>,
    pub vram_total_mb: Option<u64>,
}

/// Rate-limited wrapper around `sysinfo::System` and optional `nvidia-smi` queries.
///
/// Created and polled exclusively on the dedicated background telemetry thread so
/// interactive UI and render threads never block on OS telemetry or subprocesses.
pub(crate) struct TelemetryCollector {
    system: Option<System>,
}

impl TelemetryCollector {
    pub(crate) fn new() -> Self {
        let refresh = RefreshKind::nothing()
            .with_memory(MemoryRefreshKind::everything())
            .with_cpu(CpuRefreshKind::nothing().with_usage());
        let mut system = System::new_with_specifics(refresh).ok();
        if let Some(sys) = system.as_mut() {
            sys.refresh_cpu_usage();
        }
        Self { system }
    }

    pub(crate) fn poll(&mut self, query_gpu: bool) -> SystemTelemetry {
        let mut telemetry = SystemTelemetry::default();

        if let Some(sys) = self.system.as_mut() {
            sys.refresh_memory();
            sys.refresh_cpu_usage();

            telemetry.cpu_usage_percent = sys.global_cpu_usage();
            telemetry.ram_total_mb = sys.total_memory() / BYTES_PER_MIB;
            telemetry.ram_used_mb = sys.used_memory() / BYTES_PER_MIB;

            if let Ok(pid) = sysinfo::get_current_pid() {
                sys.refresh_processes_specifics(
                    ProcessesToUpdate::Some(&[pid]),
                    true,
                    ProcessRefreshKind::nothing().with_memory(),
                );
                if let Some(proc_info) = sys.process(pid) {
                    telemetry.process_rss_mb = proc_info.memory() / BYTES_PER_MIB;
                    telemetry.thread_count =
                        proc_info.tasks().map_or(1, |tasks| tasks.len().max(1));
                }
            }
        }

        if query_gpu {
            let gpu = query_nvidia_smi();
            telemetry.gpu_name = gpu.name;
            telemetry.gpu_util_percent = gpu.util_percent;
            telemetry.vram_used_mb = gpu.vram_used_mb;
            telemetry.vram_total_mb = gpu.vram_total_mb;
        }

        telemetry
    }
}

#[derive(Debug, Default)]
struct PublishedSnapshot {
    generation: u64,
    telemetry: SystemTelemetry,
}

#[derive(Debug, Default)]
struct WorkerControl {
    refresh_requested: bool,
    shutdown: bool,
    completed_generation: u64,
}

struct TelemetrySharedState {
    snapshot: RwLock<PublishedSnapshot>,
    generation: AtomicU64,
    control: Mutex<WorkerControl>,
    wake: Condvar,
    finished: Condvar,
    worker_running: AtomicBool,
}

impl TelemetrySharedState {
    fn new() -> Self {
        Self {
            snapshot: RwLock::new(PublishedSnapshot::default()),
            generation: AtomicU64::new(0),
            control: Mutex::new(WorkerControl::default()),
            wake: Condvar::new(),
            finished: Condvar::new(),
            worker_running: AtomicBool::new(false),
        }
    }
}

struct RunningStateGuard {
    shared: Arc<TelemetrySharedState>,
}

impl Drop for RunningStateGuard {
    fn drop(&mut self) {
        self.shared.worker_running.store(false, Ordering::Release);
        let mut ctrl = lock_mutex(&self.shared.control);
        ctrl.shutdown = true;
        self.shared.finished.notify_all();
    }
}

/// Non-blocking background worker that collects OS and GPU telemetry off the caller thread.
///
/// The worker stays parked on a `Condvar` (consuming 0% CPU when idle) until woken by
/// [`Self::request_refresh`], coalesces overlapping refresh requests into a single pending
/// poll, publishes snapshots via a short-held `RwLock` + atomic generation counter, and
/// signals and joins the background thread cleanly on [`Drop`].
pub struct TelemetryWorker {
    shared: Arc<TelemetrySharedState>,
    join_handle: Option<JoinHandle<()>>,
}

impl Default for TelemetryWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryWorker {
    /// Spawn a background worker backed by lazy `sysinfo` + optional `nvidia-smi` polling.
    #[must_use]
    pub fn new() -> Self {
        let mut collector: Option<TelemetryCollector> = None;
        Self::with_collector(move || {
            let active = collector.get_or_insert_with(TelemetryCollector::new);
            active.poll(true)
        })
    }

    /// Spawn a background worker using a custom telemetry collection closure.
    ///
    /// Useful for deterministic unit and regression tests without spawning external tools.
    #[must_use]
    pub fn with_collector<F>(mut poll_fn: F) -> Self
    where
        F: FnMut() -> SystemTelemetry + Send + 'static,
    {
        let shared = Arc::new(TelemetrySharedState::new());
        shared.worker_running.store(true, Ordering::Release);

        let worker_shared = Arc::clone(&shared);
        let spawn_result = thread::Builder::new()
            .name(TELEMETRY_THREAD_NAME.to_string())
            .spawn(move || {
                let _running_guard = RunningStateGuard {
                    shared: Arc::clone(&worker_shared),
                };

                loop {
                    {
                        let mut ctrl = lock_mutex(&worker_shared.control);
                        while !ctrl.refresh_requested && !ctrl.shutdown {
                            ctrl = wait_condvar(&worker_shared.wake, ctrl);
                        }
                        if ctrl.shutdown {
                            break;
                        }
                        ctrl.refresh_requested = false;
                    }

                    // Run all OS/subprocess telemetry polling strictly outside any lock.
                    let sample = poll_fn();

                    // Bail immediately if shutdown arrived while the poll was in flight.
                    if lock_mutex(&worker_shared.control).shutdown {
                        break;
                    }

                    let next_gen = worker_shared
                        .generation
                        .load(Ordering::Acquire)
                        .wrapping_add(1);
                    {
                        let mut published = lock_write(&worker_shared.snapshot);
                        published.generation = next_gen;
                        published.telemetry = sample;
                    }
                    worker_shared.generation.store(next_gen, Ordering::Release);

                    {
                        let mut ctrl = lock_mutex(&worker_shared.control);
                        ctrl.completed_generation = next_gen;
                        worker_shared.finished.notify_all();
                    }
                }
            });

        let join_handle = match spawn_result {
            Ok(handle) => Some(handle),
            Err(_) => {
                shared.worker_running.store(false, Ordering::Release);
                None
            }
        };

        Self {
            shared,
            join_handle,
        }
    }

    /// Request an asynchronous telemetry refresh without blocking the caller thread.
    ///
    /// Multiple requests made while a poll is already pending or in flight coalesce into
    /// a single follow-up poll so work never queues without bound.
    pub fn request_refresh(&self) {
        let mut ctrl = lock_mutex(&self.shared.control);
        if ctrl.shutdown {
            return;
        }
        ctrl.refresh_requested = true;
        self.shared.wake.notify_one();
    }

    /// Return the monotonic number of snapshots published by the worker (lock-free).
    #[must_use]
    pub fn snapshot_generation(&self) -> u64 {
        self.shared.generation.load(Ordering::Acquire)
    }

    /// Return the total number of completed background telemetry polls (lock-free).
    #[must_use]
    pub fn completed_polls(&self) -> u64 {
        self.snapshot_generation()
    }

    /// Return `true` while the background telemetry thread is alive.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.shared.worker_running.load(Ordering::Acquire)
    }

    /// Attempt to read the latest published `(generation, SystemTelemetry)` without blocking.
    ///
    /// Returns `None` only in the rare nanosecond window where the worker is swapping in a
    /// freshly completed snapshot, allowing interactive callers to keep their cached copy.
    #[must_use]
    pub fn try_read_snapshot(&self) -> Option<(u64, SystemTelemetry)> {
        match self.shared.snapshot.try_read() {
            Ok(guard) => Some((guard.generation, guard.telemetry.clone())),
            Err(TryLockError::WouldBlock) => None,
            Err(TryLockError::Poisoned(poisoned)) => {
                let guard = poisoned.into_inner();
                Some((guard.generation, guard.telemetry.clone()))
            }
        }
    }

    /// Read the latest published `(generation, SystemTelemetry)` snapshot.
    #[must_use]
    pub fn read_snapshot(&self) -> (u64, SystemTelemetry) {
        let guard = match self.shared.snapshot.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        (guard.generation, guard.telemetry.clone())
    }

    /// Return a clone of the latest published `SystemTelemetry` snapshot.
    #[must_use]
    pub fn latest_snapshot(&self) -> SystemTelemetry {
        self.read_snapshot().1
    }

    /// Wait up to `timeout` until at least `target_generation` snapshots have been published.
    ///
    /// Returns `true` if `target_generation` was reached, or `false` on timeout or shutdown.
    #[must_use]
    pub fn wait_for_generation(&self, target_generation: u64, timeout: Duration) -> bool {
        let Some(deadline) = Instant::now().checked_add(timeout) else {
            return false;
        };
        let mut ctrl = lock_mutex(&self.shared.control);
        while ctrl.completed_generation < target_generation && !ctrl.shutdown {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            if remaining.is_zero() {
                break;
            }
            let (next_ctrl, wait_res) =
                wait_condvar_timeout(&self.shared.finished, ctrl, remaining);
            ctrl = next_ctrl;
            if wait_res.timed_out() {
                break;
            }
        }
        ctrl.completed_generation >= target_generation
    }

    /// Signal the background worker to exit and join its thread cleanly.
    ///
    /// Idempotent; automatically invoked on [`Drop`].
    pub fn shutdown(&mut self) {
        {
            let mut ctrl = lock_mutex(&self.shared.control);
            ctrl.shutdown = true;
            self.shared.wake.notify_all();
            self.shared.finished.notify_all();
        }
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for TelemetryWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn lock_mutex<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn lock_write<T>(rwlock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    match rwlock.write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn wait_condvar<'a, T>(condvar: &Condvar, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
    match condvar.wait(guard) {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn wait_condvar_timeout<'a, T>(
    condvar: &Condvar,
    guard: MutexGuard<'a, T>,
    duration: Duration,
) -> (MutexGuard<'a, T>, std::sync::WaitTimeoutResult) {
    match condvar.wait_timeout(guard, duration) {
        Ok(res) => res,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Fast pure-Rust process resident memory sample in MiB without `sysinfo` or `nvidia-smi`.
///
/// Reads `/proc/self/status` (`VmRSS`) on Linux in ~20-30 µs for accurate benchmark sampling.
#[must_use]
pub fn poll_process_rss_mb_now() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        parse_proc_status_vm_rss_kib(&status).map(|kib| kib / 1024)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Parse the `VmRSS:` line (in KiB) from Linux `/proc/self/status` contents.
pub(crate) fn parse_proc_status_vm_rss_kib(contents: &str) -> Option<u64> {
    for line in contents.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let value_str = rest.split_whitespace().next()?;
            return value_str.parse::<u64>().ok();
        }
    }
    None
}

/// Parse CSV output from `nvidia-smi --query-gpu=name,utilization.gpu,memory.used,memory.total --format=csv,noheader,nounits`.
pub(crate) fn parse_nvidia_smi_csv(stdout: &str) -> NvidiaGpuStats {
    let Some(first_line) = stdout.lines().map(str::trim).find(|line| !line.is_empty()) else {
        return NvidiaGpuStats::default();
    };
    let parts: Vec<&str> = first_line.split(',').map(str::trim).collect();
    if parts.len() < 4 {
        return NvidiaGpuStats::default();
    }

    let name = if parts[0].is_empty() || parts[0].eq_ignore_ascii_case("N/A") {
        None
    } else {
        Some(parts[0].to_string())
    };
    let util_percent = parts[1].parse::<f32>().ok().filter(|v| v.is_finite());
    let vram_used_mb = parts[2].parse::<u64>().ok();
    let vram_total_mb = parts[3].parse::<u64>().ok();

    NvidiaGpuStats {
        name,
        util_percent,
        vram_used_mb,
        vram_total_mb,
    }
}

fn query_nvidia_smi() -> NvidiaGpuStats {
    let mut child = match Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return NvidiaGpuStats::default(),
    };
    let deadline = Instant::now().checked_add(NVIDIA_SMI_TIMEOUT);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                let mut stdout = String::new();
                if let Some(mut pipe) = child.stdout.take() {
                    use std::io::Read;
                    if pipe.read_to_string(&mut stdout).is_err() {
                        return NvidiaGpuStats::default();
                    }
                }
                return parse_nvidia_smi_csv(&stdout);
            }
            Ok(Some(_)) | Err(_) => return NvidiaGpuStats::default(),
            Ok(None) => {}
        }
        if deadline.is_none_or(|limit| Instant::now() >= limit) {
            let _ = child.kill();
            let _ = child.wait();
            return NvidiaGpuStats::default();
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::{NvidiaGpuStats, parse_nvidia_smi_csv, parse_proc_status_vm_rss_kib};

    #[test]
    fn parse_nvidia_smi_csv_handles_valid_and_malformed_lines() {
        let parsed = parse_nvidia_smi_csv("NVIDIA GeForce RTX 3080, 42, 3100, 10240\n");
        assert_eq!(
            parsed,
            NvidiaGpuStats {
                name: Some("NVIDIA GeForce RTX 3080".to_string()),
                util_percent: Some(42.0),
                vram_used_mb: Some(3100),
                vram_total_mb: Some(10240),
            }
        );

        let na = parse_nvidia_smi_csv("N/A, N/A, N/A, N/A");
        assert_eq!(na, NvidiaGpuStats::default());

        assert_eq!(parse_nvidia_smi_csv(""), NvidiaGpuStats::default());
        assert_eq!(parse_nvidia_smi_csv("malformed"), NvidiaGpuStats::default());
    }

    #[test]
    fn parse_proc_status_vm_rss_extracts_kib() {
        let sample =
            "Name:\taurex-editor\nVmPeak:\t  500000 kB\nVmRSS:\t  131072 kB\nThreads:\t8\n";
        assert_eq!(parse_proc_status_vm_rss_kib(sample), Some(131_072));
        assert_eq!(parse_proc_status_vm_rss_kib("Name:\tfoo\n"), None);
    }
}

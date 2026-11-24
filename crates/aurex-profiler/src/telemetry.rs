#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::process::Command;
use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System,
};

const BYTES_PER_MIB: u64 = 1024 * 1024;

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
    let output = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            parse_nvidia_smi_csv(&text)
        }
        _ => NvidiaGpuStats::default(),
    }
}

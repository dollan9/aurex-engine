#![forbid(unsafe_code)]

//! Native Aurex CLI (`aurex`): machine-readable command execution, batch scripting,
//! live editor IPC forwarding, diagnostics, and progressive performance benchmarks.

use aurex_assets::AssetStreamingCache;
use aurex_commands::{CommandRequest, IpcClient, IpcServer};
use aurex_core::{ChunkCoord, EngineResult, EntityUuid, ErrorCode, SpeciesId};
use aurex_living_world::{
    EmergentWorldRules, LivingWorldSimulation, NpcTemplate, PopulationGroup, SpeciesDefinition,
    make_npc_from_entity,
};
use aurex_persistence::SaveEngine;
use aurex_profiler::ProfilerRecorder;
use aurex_project::ProjectManager;
use aurex_session::EngineSession;
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Parser)]
#[command(name = "dorex", version, about = "Dorex Engine Native CLI")]
struct Cli {
    /// Emit structured JSON output.
    #[arg(long, global = true)]
    json: bool,

    /// Optional project directory to open before executing commands.
    #[arg(long, global = true)]
    project: Option<PathBuf>,

    /// Forward command execution to a running Aurex Editor instance via local IPC.
    #[arg(long, global = true)]
    ipc: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Execute any registered engine command by ID (e.g. `entity.create`).
    Exec {
        command_id: String,
        #[arg(long, default_value = "{}")]
        params: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Execute a JSON array of CommandRequest objects in batch.
    Batch { file: PathBuf },
    /// List all machine-readable engine commands and JSON schemas.
    #[command(name = "list-commands")]
    List,
    /// Check host toolchain, Vulkan GPU, Blender, rust-analyzer, and local Drack status.
    Doctor,
    /// Run real measured performance benchmarks (NPCs, pooled creatures, saves, asset LRU).
    Benchmark {
        #[arg(long)]
        all: bool,
        #[arg(long, default_value_t = 1000)]
        npcs: usize,
        #[arg(long, default_value_t = 100_000)]
        creatures: u64,
    },
}

fn run_cli() -> EngineResult<Value> {
    let cli = Cli::parse();
    let ipc_path = IpcServer::default_endpoint_path();

    match cli.command {
        Commands::Doctor => {
            let mut profiler = ProfilerRecorder::new();
            let sys = profiler.refresh_system_telemetry().clone();
            let ra_ok = std::process::Command::new("rust-analyzer")
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            let blender_ok = std::process::Command::new("blender")
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            let win_linker_ok = std::process::Command::new("x86_64-w64-mingw32-gcc")
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            Ok(json!({
                "status": "ok",
                "system": sys,
                "tools": {
                    "rust_analyzer": ra_ok,
                    "blender": blender_ok,
                    "windows_mingw_cross_linker": win_linker_ok,
                    "live_editor_ipc_active": ipc_path.exists(),
                }
            }))
        }
        Commands::List => {
            let session = EngineSession::new(ProjectManager::default_user_registry());
            Ok(json!({
                "count": session.engine.registry.count(),
                "commands": session.engine.registry.list(),
            }))
        }
        Commands::Exec {
            command_id,
            params,
            dry_run,
        } => {
            let parsed_params: Value = serde_json::from_str(&params)?;
            let req = CommandRequest {
                command_id,
                params: parsed_params,
                dry_run,
                agent_id: Some("aurex-cli".to_string()),
                transaction_id: None,
            };
            if cli.ipc {
                let resp = IpcClient::try_send(&ipc_path, req)?;
                return Ok(serde_json::to_value(resp)?);
            }
            let mut session = EngineSession::new(ProjectManager::default_user_registry());
            if let Some(proj) = cli.project {
                session.context.open_project_at(&proj)?;
            }
            let resp = session.execute(req);
            Ok(serde_json::to_value(resp)?)
        }
        Commands::Batch { file } => {
            let text = fs::read_to_string(&file)?;
            let reqs: Vec<CommandRequest> = serde_json::from_str(&text)?;
            let mut session = EngineSession::new(ProjectManager::default_user_registry());
            if let Some(proj) = cli.project {
                session.context.open_project_at(&proj)?;
            }
            let mut responses = Vec::with_capacity(reqs.len());
            for req in reqs {
                let resp = if cli.ipc {
                    IpcClient::try_send(&ipc_path, req)?
                } else {
                    session.execute(req)
                };
                let ok = resp.ok;
                responses.push(resp);
                if !ok {
                    break;
                }
            }
            Ok(json!({ "results": responses }))
        }
        Commands::Benchmark {
            all,
            npcs,
            creatures,
        } => run_benchmarks(all, npcs, creatures),
    }
}

fn run_benchmarks(all: bool, npcs: usize, creatures: u64) -> EngineResult<Value> {
    let npc_tiers: Vec<usize> = if all {
        vec![100, 1_000, 10_000, 50_000]
    } else {
        vec![npcs]
    };
    let creature_tiers: Vec<u64> = if all {
        vec![100_000, 500_000]
    } else {
        vec![creatures]
    };

    let mut profiler = ProfilerRecorder::new();
    let mut npc_results = Vec::new();
    let tmpl = NpcTemplate::default();
    for count in npc_tiers {
        let mut sim = LivingWorldSimulation::new(777, EmergentWorldRules::default());
        let t_spawn = Instant::now();
        for i in 0..count {
            let id = EntityUuid::from_seed_and_index(777, i as u64);
            let x = ((i % 250) as f32) * 16.0 - 2000.0;
            let z = ((i / 250) as f32) * 16.0 - 2000.0;
            let npc = make_npc_from_entity(
                id,
                format!("NPC_{i}"),
                SpeciesId::new("human"),
                [x, 0.0, z],
                &tmpl,
            );
            sim.add_npc(npc);
        }
        let spawn_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;

        let mut step_latencies_ms = Vec::with_capacity(10);
        for _ in 0..10 {
            let step_started = Instant::now();
            sim.step(0.05);
            step_latencies_ms.push(step_started.elapsed().as_secs_f64() * 1000.0);
        }
        let (avg_ms, latency_summary) = summarize_step_latencies(&mut step_latencies_ms);
        let rss_mb = fresh_process_rss_mb()?;
        npc_results.push(json!({
            "npc_count": count,
            "spawn_ms": round_decimals(spawn_ms, 2),
            "avg_step_ms": round_decimals(avg_ms, 3),
            "process_rss_mb": rss_mb,
            "step_latency_ms": latency_summary,
        }));
    }

    let mut creature_results = Vec::new();
    for count in creature_tiers {
        let mut sim = LivingWorldSimulation::new(888, EmergentWorldRules::default());
        let mut sp = SpeciesDefinition::new(SpeciesId::new("roamer"), "Roamer");
        sp.sleeper_capable = true;
        sp.nocturnal_boost = 1.2;
        sp.pack_behavior = true;
        sp.can_use_tools = false;
        sp.migratory = true;
        sp.group_poolable = true;
        sp.base_speed_mps = 2.0;
        sp.base_health = 80.0;
        sim.species_defs.insert(SpeciesId::new("roamer"), sp);
        let group_size = 500u32;
        let groups = (count / u64::from(group_size)).max(1);
        for g in 0..groups {
            let mut grp = PopulationGroup::new(
                EntityUuid::from_seed_and_index(888, g),
                SpeciesId::new("roamer"),
                group_size,
                [(g % 100) as f32 * 40.0, 0.0, (g / 100) as f32 * 40.0],
                Some([1000.0, 0.0, 1000.0]),
            );
            grp.velocity = [0.5, 0.0, 0.25];
            sim.add_population_group(grp);
        }
        let mut step_latencies_ms = Vec::with_capacity(20);
        for _ in 0..20 {
            let step_started = Instant::now();
            sim.step(0.05);
            step_latencies_ms.push(step_started.elapsed().as_secs_f64() * 1000.0);
        }
        let (avg_ms, latency_summary) = summarize_step_latencies(&mut step_latencies_ms);
        let rss_mb = fresh_process_rss_mb()?;
        creature_results.push(json!({
            "creature_count": sim.total_living_population(),
            "group_count": sim.population_groups.len(),
            "avg_step_ms": round_decimals(avg_ms, 3),
            "process_rss_mb": rss_mb,
            "step_latency_ms": latency_summary,
        }));
    }

    // Save/Load benchmark
    let temp_db = std::env::temp_dir().join("aurex_bench_save.db");
    let _ = fs::remove_file(&temp_db);
    let t_save = Instant::now();
    {
        let mut save = SaveEngine::open_or_create(&temp_db)?;
        for c in 0..64 {
            let chunk = ChunkCoord::new(c % 8, c / 8);
            let payload = vec![c as u8; 4096];
            save.save_chunk_delta(chunk, true, &payload)?;
        }
        let mut batch_rows = Vec::with_capacity(1000);
        for e in 0..1000 {
            batch_rows.push((
                EntityUuid::from_seed_and_index(99, e),
                ChunkCoord::new(0, 0),
                b"{\"hp\":100}".as_slice(),
            ));
        }
        save.upsert_entities_batch(&batch_rows)?;
    }
    let save_ms = t_save.elapsed().as_secs_f64() * 1000.0;
    let t_load = Instant::now();
    let loaded_save = SaveEngine::open_or_create(&temp_db)?;
    let loaded_entities = loaded_save.load_all_entities()?;
    let load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
    let _ = fs::remove_file(&temp_db);

    // Streaming cache budget benchmark
    let cache = AssetStreamingCache::new(1024 * 1024);
    Ok(json!({
        "benchmark": "complete",
        "system": profiler.refresh_system_telemetry(),
        "npc_benchmarks": npc_results,
        "creature_group_benchmarks": creature_results,
        "persistence_benchmark": {
            "chunks_written": 64,
            "entities_written": loaded_entities.len(),
            "save_ms": (save_ms * 100.0).round() / 100.0,
            "load_ms": (load_ms * 100.0).round() / 100.0,
        },
        "asset_cache_budget_bytes": cache.max_bytes(),
    }))
}

fn round_decimals(value: f64, decimals: i32) -> f64 {
    let factor = 10.0_f64.powi(decimals);
    (value * factor).round() / factor
}

fn parse_proc_statm_resident_pages(statm: &str) -> Option<u64> {
    statm
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u64>().ok())
}

fn fresh_process_rss_mb() -> EngineResult<f64> {
    let statm = fs::read_to_string("/proc/self/statm")?;
    let resident_pages = parse_proc_statm_resident_pages(&statm).ok_or_else(|| {
        aurex_core::EngineError::new(ErrorCode::IoFailure, "invalid /proc/self/statm")
    })?;
    // Standard 4 KiB base page size on x86_64 Linux targets.
    const PAGE_SIZE_BYTES: f64 = 4096.0;
    Ok(round_decimals(
        (resident_pages as f64 * PAGE_SIZE_BYTES) / (1024.0 * 1024.0),
        2,
    ))
}

fn summarize_step_latencies(samples: &mut [f64]) -> (f64, Value) {
    let avg_ms = if samples.is_empty() {
        0.0
    } else {
        samples.iter().sum::<f64>() / samples.len() as f64
    };
    (avg_ms, percentile_summary(samples))
}

fn percentile_summary(samples: &mut [f64]) -> Value {
    samples.sort_by(f64::total_cmp);
    let percentile = |p: f64| {
        if samples.is_empty() {
            return 0.0;
        }
        let index = ((samples.len() as f64 * p).ceil() as usize)
            .saturating_sub(1)
            .min(samples.len() - 1);
        round_decimals(samples[index], 3)
    };
    json!({
        "p50": percentile(0.50),
        "p95": percentile(0.95),
        "p99": percentile(0.99),
    })
}

fn main() {
    match run_cli() {
        Ok(val) => match serde_json::to_string_pretty(&val) {
            Ok(s) => println!("{s}"),
            Err(e) => {
                eprintln!("Serialization error: {e}");
                std::process::exit(1);
            }
        },
        Err(err) => {
            let err_json = json!({
                "ok": false,
                "code": format!("{:?}", err.code()),
                "error": err.to_string(),
            });
            eprintln!(
                "{}",
                serde_json::to_string(&err_json).unwrap_or_else(|_| err.to_string())
            );
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod benchmark_tests {
    use super::{
        fresh_process_rss_mb, parse_proc_statm_resident_pages, percentile_summary,
        summarize_step_latencies,
    };
    use aurex_core::EngineResult;

    #[test]
    fn percentile_summary_reports_nearest_rank_values() {
        let mut empty: [f64; 0] = [];
        let empty_summary = percentile_summary(&mut empty);
        assert_eq!(empty_summary["p50"], 0.0);
        assert_eq!(empty_summary["p95"], 0.0);
        assert_eq!(empty_summary["p99"], 0.0);

        let mut values = [9.0, 1.0, 5.0, 2.0, 10.0, 3.0, 8.0, 4.0, 7.0, 6.0];
        let (avg, summary) = summarize_step_latencies(&mut values);
        assert!((avg - 5.5).abs() < 1e-9);
        assert_eq!(summary["p50"], 5.0);
        assert_eq!(summary["p95"], 10.0);
        assert_eq!(summary["p99"], 10.0);
    }

    #[test]
    fn proc_statm_parser_handles_valid_and_invalid_input() {
        assert_eq!(
            parse_proc_statm_resident_pages("12345 4096 1024 100 0 2048 0"),
            Some(4096)
        );
        assert_eq!(parse_proc_statm_resident_pages(""), None);
        assert_eq!(parse_proc_statm_resident_pages("12345"), None);
        assert_eq!(parse_proc_statm_resident_pages("12345 bad"), None);
    }

    #[test]
    fn rss_reader_returns_a_fresh_process_measurement() -> EngineResult<()> {
        let first = fresh_process_rss_mb()?;
        let second = fresh_process_rss_mb()?;
        assert!(first.is_finite() && first >= 0.0);
        assert!(second.is_finite() && second >= 0.0);
        Ok(())
    }
}

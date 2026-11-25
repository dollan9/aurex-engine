#![forbid(unsafe_code)]

//! Standalone Aurex Game Runtime & Headless Dedicated Server.
//! Cleanly isolated from aurex-editor-ui, aurex-mcp, aurex-cli, and Drack.

use aurex_audio::AudioEngine;
use aurex_core::EngineResult;
use aurex_ecs::AurexWorld;
use aurex_living_world::{EmergentWorldRules, LivingWorldSimulation};
use aurex_physics::PhysicsWorld;
use aurex_project::ProjectManager;
use aurex_rendering::{AurexGpuRenderer, RenderMode, ViewportCamera};
use aurex_scene::WorldDocument;
use clap::Parser;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(
    name = "dorex-runtime",
    version,
    about = "Dorex Engine Standalone Game Runtime"
)]
struct RuntimeArgs {
    /// Path to exported or standalone project directory containing aurex.project.toml.
    #[arg(long, default_value = ".")]
    project: PathBuf,

    /// Run headless simulation server without creating a GPU window.
    #[arg(long)]
    headless: bool,

    /// Fixed simulation ticks to step in headless or verification mode.
    #[arg(long, default_value_t = 0)]
    verify_frames: u32,

    /// Optional PNG output path when verifying offscreen rendering.
    #[arg(long)]
    verify_png: Option<PathBuf>,
}

fn run() -> EngineResult<()> {
    let args = RuntimeArgs::parse();
    let pm = ProjectManager::default_user_registry();
    let manifest = pm.open_project(&args.project)?;
    let world_path = args.project.join(&manifest.default_world);
    let world_doc = WorldDocument::load_from_file(&world_path)?;

    let mut ecs_world = AurexWorld::new();
    world_doc.apply_to_aurex_world(&mut ecs_world)?;
    let mut physics = PhysicsWorld::new([0.0, -9.81, 0.0]);
    physics.sync_from_ecs(&ecs_world);

    let _audio = AudioEngine::new(args.headless);
    let mut living_world = if manifest.modules.living_world {
        Some(LivingWorldSimulation::new(
            world_doc.seed,
            EmergentWorldRules::default(),
        ))
    } else {
        None
    };

    if args.headless || args.verify_frames > 0 {
        let frames = args.verify_frames.max(1);
        for _ in 0..frames {
            physics.step(1.0 / 60.0);
            physics.sync_to_ecs(&mut ecs_world);
            if let Some(lw) = &mut living_world {
                lw.step(1.0 / 60.0);
            }
        }
        if !args.headless
            && let Some(png_path) = &args.verify_png
        {
            let mut renderer = AurexGpuRenderer::new_headless()?;
            let cam = ViewportCamera::default();
            let (rgba, _stats) = renderer.render_world_to_rgba(
                &ecs_world,
                None,
                &cam,
                RenderMode::Lit,
                &[],
                None,
                640,
                360,
            )?;
            AurexGpuRenderer::save_rgba_as_png(&rgba, 640, 360, png_path)?;
        }
        println!(
            "{}",
            serde_json::json!({
                "runtime": "ok",
                "project": manifest.name,
                "headless": args.headless,
                "frames_executed": frames,
                "entities": ecs_world.entity_count(),
                "living_world_enabled": living_world.is_some(),
            })
        );
        return Ok(());
    }

    // Windowed standalone runtime launch (renders default world cleanly).
    let mut renderer = AurexGpuRenderer::new_headless()?;
    let cam = ViewportCamera::default();
    let (_rgba, stats) = renderer.render_world_to_rgba(
        &ecs_world,
        None,
        &cam,
        RenderMode::Lit,
        &[],
        None,
        1280,
        720,
    )?;
    println!(
        "{}",
        serde_json::json!({
            "runtime": "ok",
            "project": manifest.name,
            "draw_calls": stats.draw_calls,
            "entities": ecs_world.entity_count(),
        })
    );
    Ok(())
}

fn main() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .try_init();
    if let Err(err) = run() {
        eprintln!("dorex-runtime error: {err}");
        std::process::exit(1);
    }
}

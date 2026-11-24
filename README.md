# Aurex Engine

A general-purpose, native desktop, AI-native 3D Game Engine written in pure safe Rust (`#![forbid(unsafe_code)]`).

Aurex Engine ships as four standalone native binaries backed by a modular 21-crate Rust workspace:
- **`aurex-editor`**: Native desktop studio (`winit` + `wgpu` + `egui` / `egui_dock`) with Project Manager, real 3D PBR Viewport, World Outliner, Inspector, Asset Browser, 26 Workspaces, Command Palette (`Ctrl+P`), Visual Scripting node graph, Script Editor (`syntect`), and World Observer.
- **`aurex`**: Native CLI driving the shared `CommandEngine` with JSON output, schema listing, loopback IPC control over a running editor, host diagnostics (`aurex doctor`), and reproducible hardware benchmarks (`aurex benchmark --all`).
- **`aurex-mcp`**: Native JSON-RPC 2.0 Model Context Protocol server exposing all registered engine tools and world resources over stdio or authenticated local loopback IPC.
- **`aurex-runtime`**: Isolated game executable and dedicated headless server runtime containing zero editor, CLI, MCP, or Drack dependencies.

## Key Capabilities
- **Empty Project Guarantees**: New Empty Projects start with zero starter entities and zero preloaded gameplay modules.
- **Modular Gameplay Architecture**: 19 independently toggleable gameplay modules (`aurex-gameplay`), custom Rust components, custom Blueprint nodes, native plugins, and topologically ordered mods (`aurex-scripting`).
- **Real 3D Rendering & Simulation**: `wgpu` 30.0 PBR forward renderer + WGSL shaders (`pbr.wgsl`, `lines.wgsl`, `sky.wgsl`), Rapier 3D physics (`aurex-physics`), skeletal animation & two-bone IK (`aurex-animation`), spatial audio & ducking (`aurex-audio`), terrain sculpting/voxel digging/worldgen/A* navigation (`aurex-world`), and SQLite WAL + Zstd delta persistence (`aurex-persistence`).
- **Optional Living World & NPC Engine**: Seed-deterministic 4-tier Simulation LOD (`SimLod0` to `SimLod3`), non-omniscient vision/hearing/scent perception, memory & rumor sharing, offline hybrid Utility/GOAP/BehaviorTree `BrainGraph`s, autonomous factions, multi-round offscreen raids with seamless mid-raid `SimLod0` promotion, and pooled population management (`aurex-living-world`).

## Quick Start
```bash
# Check toolchain and host environment
aurex doctor

# Launch Native Desktop Editor
aurex-editor

# List machine-readable engine commands
aurex list-commands

# Run MCP server self-test
aurex-mcp --self-test

# Execute standalone project headlessly
aurex-runtime --project test-projects/orbital-puzzle --headless --verify-frames 5
```

## Documentation Index
See [docs/MASTER_SPEC.md](docs/MASTER_SPEC.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/ENGINE_FEATURE_MATRIX.md](docs/ENGINE_FEATURE_MATRIX.md), [docs/IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md), and [docs/PERFORMANCE_BASELINE.md](docs/PERFORMANCE_BASELINE.md).

# Dorex Engine

A general-purpose, native desktop, AI-native 3D Game Engine written in pure safe Rust (`#![forbid(unsafe_code)]`).

Dorex Engine ships as four standalone native binaries (and a portable Linux AppImage) backed by a modular 21-crate Rust workspace:
- **`dorex-editor`**: Native desktop studio (`winit` + `wgpu` + `egui` / `egui_dock`) with Project Manager, real 3D PBR instanced Viewport, World Outliner, Inspector, Asset Browser, 26 Workspaces, Command Palette (`Ctrl+P`), Visual Scripting 2.0 node graph, Script Editor (`syntect`), and World Observer.
- **`dorex`**: Native CLI driving the shared 60-command `CommandEngine` with JSON output, schema listing, loopback IPC control over a running editor, host diagnostics (`dorex doctor`), and reproducible hardware benchmarks (`dorex benchmark --all`).
- **`dorex-mcp`**: Native JSON-RPC 2.0 Model Context Protocol server exposing all 60 registered engine tools and world resources over stdio or authenticated local loopback IPC.
- **`dorex-runtime`**: Isolated game executable and dedicated headless server runtime containing zero editor, CLI, MCP, or Drack dependencies.

## Key Capabilities
- **Empty Project Guarantees**: New Empty Projects start with zero starter entities and zero preloaded gameplay modules.
- **Modular Gameplay & World Architecture**: 19 independently toggleable gameplay modules (`ResourcePoolSet`, `AbilitySystem`, `SpatialZoneSystem` with portals and `Directional`/`ZeroG`/`RadialPlanet` gravity), custom Rust components, Universal Blueprints 2.0, `Spline3D`, `DungeonGenerator`, `AtmosphereSystem`, native plugins, and topologically ordered mods.
- **Real 3D Rendering & Simulation**: `wgpu` 30.0 PBR forward renderer with hardware `VertexStepMode::Instance` instancing and WGSL shaders (`pbr.wgsl`, `lines.wgsl`, `sky.wgsl`), Rapier 3D physics, skeletal animation & two-bone IK, spatial audio & ducking, terrain sculpting/voxel digging/worldgen/A* navigation, and transactional SQLite WAL + Zstd batch persistence.
- **Optional Living World & NPC Engine**: Seed-deterministic 4-tier Simulation LOD (`SimLod0` to `SimLod3`) with LOD-staggered cadence and parallel `rayon` evaluation, non-omniscient vision/hearing/scent perception, earned-trust companion recruitment, partnerships/offspring/aging, faction leader succession, trade caravans, sleeper building awakening, and pooled population management.

## Quick Start
```bash
# Launch portable Linux AppImage
./dist/Dorex_Engine-0.2.0-x86_64.AppImage

# Check toolchain and host environment
dorex doctor

# Launch installed Native Desktop Editor
dorex-editor

# List all 60 machine-readable engine commands
dorex list-commands

# Run MCP server self-test
dorex-mcp --self-test

# Execute standalone project headlessly
dorex-runtime --project test-projects/orbital-puzzle --headless --verify-frames 5
```

## Documentation Index
See [docs/MASTER_SPEC.md](docs/MASTER_SPEC.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/ENGINE_FEATURE_MATRIX.md](docs/ENGINE_FEATURE_MATRIX.md), [docs/IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md), and [docs/PERFORMANCE_BASELINE.md](docs/PERFORMANCE_BASELINE.md).

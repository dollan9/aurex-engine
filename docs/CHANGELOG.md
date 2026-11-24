# Aurex Engine - Changelog

## [0.1.0] - 2026-11-24
### Added
- Initial architecture, workspace Cargo configuration, JSON schemas (`schemas/*.schema.json`), and shared core contracts (`aurex-core`, `aurex-ecs`, `aurex-project`, `aurex-sdk`).
- Persistence (`aurex-persistence` SQLite WAL + Zstd), Asset pipeline & LRU streaming cache (`aurex-assets`), World document/prefabs/PIE/undo (`aurex-scene`), Telemetry profiler (`aurex-profiler`), and `CommandEngine` + authenticated local TCP IPC (`aurex-commands`).
- Real `wgpu 30.0.2` PBR 3D renderer + WGSL shaders (`aurex-rendering`), Rapier3D physics + vehicles + ragdolls (`aurex-physics`), skeletal animation & Two-Bone IK (`aurex-animation`), spatial audio + dialogue ducking (`aurex-audio`), and rebindable input controllers (`aurex-input`).
- Rust Script compilation + diagnostics, fuel-metered Universal Blueprints & debugger, native Plugins & topological Mod manager (`aurex-scripting`).
- 4-tier Simulation LOD Living World engine, 34-field `NpcRecord`, non-omniscient `PerceptionEngine`, offline `BrainGraph`, Factions, multi-round offscreen raids with mid-raid `SimLod0` promotion, and pooled `PopulationGroup`s (`aurex-living-world`).
- Terrain sculpting/painting/voxel digging, deterministic WorldGen graphs, hierarchical A* navigation (`aurex-world`), and 19 toggleable gameplay modules (`aurex-gameplay`).
- Native desktop studio (`aurex-editor` + `aurex-editor-ui`) with Project Manager, 26 Workspaces, 3D PBR Viewport, World Observer, Script Editor, Visual Scripting canvas, CLI (`aurex`), MCP Server (`aurex-mcp`), and isolated standalone `aurex-runtime`.
- Full Acceptance Test suite A through H (`crates/aurex-acceptance`) and distinct genre sample projects (`test-projects/frontier-colony`, `test-projects/orbital-puzzle`).
- Verified release builds, real hardware benchmarks (`aurex benchmark --all`), offscreen UI+3D screenshots, complete documentation, and desktop installation (`~/.local/bin`, `~/.local/share/applications`).

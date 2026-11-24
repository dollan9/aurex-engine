# Aurex Engine - Changelog

## [0.2.0] - 2026-11-25
### Added & Changed
- **100% Command & UI Parity**: Completed all 60 registered `CommandEngine` commands (removing every `UnsupportedOperation` stub across `asset.optimize`, `entity.duplicate`, `entity.reparent`, `entity.remove_component`, `prefab.create`, `prefab.instantiate`, `project.delete`, `project.validate`, `brain.connect_nodes`, `brain.inspect`, `save.snapshot`, `save.restore`).
- **26 Functional Editor Workspaces**: Upgraded `Materials`, `Animation`, `Characters`, `UiDesigner`, `Audio`, and `Effects` with interactive controls backed by live engine crates (`aurex-animation`, `aurex-audio`, `aurex-rendering`, `aurex-gameplay`), wired `WorldObserver` to live `headless_mode`/caravans/events, wired Inspector Duplicate/Prefab/grid-snap/full property editors, added Project Manager Validate/Delete, and added 3D viewport zoom/pan/WASD/ray-AABB picking.
- **Performance Optimization**: Added GPU `VertexStepMode::Instance` instanced batching in `aurex-rendering` + `shaders/pbr.wgsl`, LOD-staggered cadence (`1/4/16`) + deterministic `rayon` evaluation + streaming `state_hash()` in `aurex-living-world` (6.2x to 34.1x faster steps, 6 MB RSS at 50k SimLod2 NPCs), and transactional `upsert_entities_batch` SQLite+Zstd persistence (`4.55x` faster batch write).
- **Future-Genre Expansion**: Added Universal Blueprints 2.0 (`ForLoop`, `DoOnce`, math/vec3/collections, resource/damage/teleport/sound/particle/message nodes), `ResourcePoolSet` + `AbilitySystem`, `SpatialZoneSystem` (`ZeroG`, `Directional`, `RadialPlanet`, `PortalLink`), `Spline3D`/`SplineSystem`, `DungeonGenerator`, `AtmosphereSystem`, and Living World depth (trust companion recruitment, partnerships/offspring/aging, faction leader succession, trade caravans, dormant sleeper awakening).
- Added Acceptance Tests `I` and `J` plus clean verification across all 21 crates and 4 binaries.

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

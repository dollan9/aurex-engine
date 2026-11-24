# Aurex Engine - 46 Core Systems Feature Matrix

Status legend: `VERIFIED` | `TESTED` | `IMPLEMENTED` | `IN DEVELOPMENT` | `SPECIFIED` | `BLOCKED`

| ID | System Name | Category | Owner Crate(s) | Status | Verification Evidence |
|---|---|---|---|---|---|
| 01 | Project Manager | General | `aurex-project`, `aurex-editor-ui` | VERIFIED | `project_tests.rs`, `editor_ui_tests.rs`, `acceptance_a`, headless screenshot |
| 02 | 3D Editor | General | `aurex-scene`, `aurex-editor-ui`, `aurex-editor` | VERIFIED | `editor_ui_tests.rs`, `acceptance_b`, offscreen UI+3D render inspected |
| 03 | Asset Manager | General | `aurex-assets` | VERIFIED | `asset_tests.rs` (4/4), `acceptance_a`, `acceptance_h` (LRU) |
| 04 | Entity & Component System | General | `aurex-core`, `aurex-ecs` | VERIFIED | `core_tests.rs` (4/4), `ecs_tests.rs` (1/1), `acceptance_a` |
| 05 | Rendering Engine | General | `aurex-rendering`, `shaders/*.wgsl` | VERIFIED | `render_tests.rs` (2/2), offscreen RTX 3080 PNG verified |
| 06 | Material Editor | General | `aurex-rendering`, `aurex-editor-ui` | VERIFIED | Material graph node actions, color editing, and live PBR evaluator verified in `render_tests.rs` & `acceptance_i` |
| 07 | Physics Engine | General | `aurex-physics` | VERIFIED | `physics_tests.rs` (4/4), `acceptance_g` |
| 08 | Animation Engine | General | `aurex-animation`, `aurex-editor-ui` | VERIFIED | `aurex-animation` unit test (1/1), Animation Studio workspace with BlendTree1D & Two-Bone IK verified in `acceptance_i` |
| 09 | Audio Engine | General | `aurex-audio`, `aurex-editor-ui` | VERIFIED | `audio_tests.rs` (4/4) incl. ducking & headless fallback; Audio Mixer workspace verified in `acceptance_i` |
| 10 | Terrain & Landscape Editor | General | `aurex-world`, `aurex-editor-ui` | VERIFIED | `world_tests.rs` (4/4), terrain brush workspace |
| 11 | World Editor | General | `aurex-scene`, `aurex-world` | VERIFIED | `scene_tests.rs` (4/4), `acceptance_a`, `acceptance_b` |
| 12 | Prefab System | General | `aurex-scene` | VERIFIED | `scene_tests.rs` (nested prefabs + overrides) |
| 13 | Universal Visual Scripting | General | `aurex-scripting`, `aurex-editor-ui` | VERIFIED | `scripting_tests.rs`, `acceptance_a`, `acceptance_b`, Visual Scripting screenshot inspected |
| 14 | UI Editor | General | `aurex-gameplay`, `aurex-editor-ui` | VERIFIED | `RuntimeUiCanvas` tested in `gameplay_tests.rs`; interactive Runtime UI Designer workspace verified in `acceptance_i` |
| 15 | Particle & Effects Editor | General | `aurex-rendering`, `aurex-editor-ui` | VERIFIED | GPU billboard emitter tested in `render_tests.rs`; Effects workspace verified in `acceptance_i` |
| 16 | Character Creator | General | `aurex-animation`, `aurex-editor-ui` | VERIFIED | Rig validation tested in `aurex-animation`; Character Creator workspace verified in `acceptance_i` |
| 17 | Gameplay Systems (19 Modules) | General | `aurex-gameplay` | VERIFIED | `gameplay_tests.rs` (5/5), `acceptance_a`, `acceptance_g` |
| 18 | Save & Persistence | General | `aurex-persistence` | VERIFIED | `persistence_tests.rs` (4/4), `acceptance_e`, benchmarked |
| 19 | Input & Player Controller | General | `aurex-input` | TESTED | `aurex-input` unit test (1/1), `acceptance_a` |
| 20 | Networking & Multiplayer | General | `aurex-gameplay` | TESTED | `gameplay_tests.rs` (authority + client-server snapshot checks) |
| 21 | Build & Export | General | `aurex-session`, `aurex-runtime` | VERIFIED | `acceptance_a` + `aurex-runtime --headless --verify-frames 5` + `CLEAN_RUNTIME_ISOLATION` |
| 22 | Global World Simulation Engine | Living World | `aurex-living-world` | VERIFIED | `living_world_tests.rs` (6/6), `acceptance_d`, `aurex benchmark --all` |
| 23 | Simulation LOD Engine | Living World | `aurex-core`, `aurex-living-world` | VERIFIED | `core_tests.rs`, `acceptance_e`, `acceptance_h` (SimLod0..3 zero-handle invariant) |
| 24 | NPC Engine | Living World | `aurex-living-world` | VERIFIED | `living_world_tests.rs`, `acceptance_c` |
| 25 | NPC Brain Editor | Living World | `aurex-living-world`, `aurex-editor-ui` | VERIFIED | `acceptance_c`, Brain Editor workspace |
| 26 | NPC Memory & Knowledge | Living World | `aurex-living-world` | VERIFIED | `living_world_tests.rs`, `acceptance_f` (non-omniscient memory + rumor sharing) |
| 27 | Faction Engine | Living World | `aurex-living-world` | VERIFIED | `living_world_tests.rs`, `acceptance_d`, `acceptance_e` |
| 28 | Relationship & Social Engine | Living World | `aurex-living-world` | VERIFIED | `living_world_tests.rs` (trust/betrayal risk, rumor propagation) |
| 29 | Population Engine | Living World | `aurex-living-world` | VERIFIED | `acceptance_d`, `acceptance_h` (500,000 pooled creatures benchmarked) |
| 30 | Creature & Monster Editor | Living World | `aurex-living-world`, `aurex-editor-ui` | VERIFIED | Data-driven `SpeciesDefinition` verified in `acceptance_g` |
| 31 | Procedural World Generation | Living World | `aurex-world` | VERIFIED | `world_tests.rs` (deterministic chunk generation + A* nav) |
| 32 | Discovery & Perception | Living World | `aurex-living-world` | VERIFIED | `acceptance_f` (no-cheating LoS, camouflage, and acoustic discovery) |
| 33 | Offscreen Combat & Event Engine | Living World | `aurex-living-world` | VERIFIED | `acceptance_e` (multi-round combat, ammo, casualties, mid-raid promotion) |
| 34 | Economy & Resource Simulation | Living World | `aurex-living-world`, `aurex-gameplay` | TESTED | Trade pacts, faction stockpiles, scarcity pricing (`gameplay_tests.rs`) |
| 35 | Dynamic Settlement Engine | Living World | `aurex-living-world` | VERIFIED | `acceptance_e`, `acceptance_g`, no forced building auto-respawn |
| 36 | World Observer | Living World | `aurex-editor-ui`, `aurex-living-world` | VERIFIED | Offscreen World Observer screenshot inspected with live NPCs/settlement |
| 37 | Native MCP Server | AI-Native | `apps/aurex-mcp` | VERIFIED | `aurex-mcp --self-test`, JSON-RPC 2.0 `initialize`/`tools/list`/`tools/call` |
| 38 | Native CLI | AI-Native | `apps/aurex-cli` | VERIFIED | `aurex doctor`, `aurex list-commands`, `aurex benchmark --all` |
| 39 | Engine API & Rust SDK | AI-Native | `aurex-sdk`, `aurex-commands` | VERIFIED | `command_tests.rs`, `acceptance_a` |
| 40 | AI Agent Orchestration | AI-Native | `aurex-commands`, `aurex-editor-ui` | VERIFIED | `acceptance_b` (live loopback IPC driving `AurexEditorApp` + audit log) |
| 41 | AI-readable Architecture | AI-Native | `schemas/`, `docs/` | VERIFIED | 7 JSON schemas + full engine docs suite |
| 42 | Performance Engine | Performance | `aurex-profiler`, `aurex-rendering` | VERIFIED | `profiler_tests.rs`, `acceptance_h` |
| 43 | Adaptive Performance | Performance | `aurex-profiler` | TESTED | `profiler_tests.rs` (`AdaptivePerformanceController`) |
| 44 | Profiler & Benchmarks | Performance | `aurex-profiler`, `apps/aurex-cli` | VERIFIED | `aurex benchmark --all` executed cleanly on target RTX 3080 host |
| 45 | Native Plugin Engine | Extension | `aurex-sdk`, `aurex-scripting` | TESTED | `scripting_tests.rs` |
| 46 | Modding Framework | Extension | `aurex-scripting` | TESTED | `scripting_tests.rs` (topological dependency loading & conflict checks) |

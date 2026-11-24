# Aurex Engine - 46 Core Systems Feature Matrix

Status legend: `SPECIFIED` | `IN DEVELOPMENT` | `IMPLEMENTED` | `TESTED` | `VERIFIED` | `BLOCKED`

| ID | System Name | Category | Owner Crate(s) | Status | Verification Evidence |
|---|---|---|---|---|---|
| 01 | Project Manager | General | `aurex-project`, `aurex-editor-ui` | TESTED | `aurex-project/tests/project_tests.rs` |
| 02 | 3D Editor | General | `aurex-scene`, `aurex-editor-ui` | IN DEVELOPMENT | Pending Milestone 5 |
| 03 | Asset Manager | General | `aurex-assets` | IN DEVELOPMENT | Pending Milestone 1 |
| 04 | Entity & Component System | General | `aurex-core`, `aurex-ecs` | TESTED | `aurex-ecs/tests/ecs_tests.rs` |
| 05 | Rendering Engine | General | `aurex-rendering` | IN DEVELOPMENT | Pending Milestone 2 |
| 06 | Material Editor | General | `aurex-rendering`, `aurex-editor-ui` | SPECIFIED | Pending Milestone 2/5 |
| 07 | Physics Engine | General | `aurex-physics` | SPECIFIED | Pending Milestone 2 |
| 08 | Animation Engine | General | `aurex-animation` | SPECIFIED | Pending Milestone 2 |
| 09 | Audio Engine | General | `aurex-audio` | SPECIFIED | Pending Milestone 2 |
| 10 | Terrain & Landscape Editor | General | `aurex-world`, `aurex-editor-ui` | SPECIFIED | Pending Milestone 4/5 |
| 11 | World Editor | General | `aurex-scene`, `aurex-world` | SPECIFIED | Pending Milestone 1/5 |
| 12 | Prefab System | General | `aurex-scene` | SPECIFIED | Pending Milestone 1 |
| 13 | Universal Visual Scripting | General | `aurex-scripting`, `aurex-editor-ui` | SPECIFIED | Pending Milestone 3/5 |
| 14 | UI Editor | General | `aurex-gameplay`, `aurex-editor-ui` | SPECIFIED | Pending Milestone 4/5 |
| 15 | Particle & Effects Editor | General | `aurex-rendering`, `aurex-editor-ui` | SPECIFIED | Pending Milestone 2/5 |
| 16 | Character Creator | General | `aurex-animation`, `aurex-editor-ui` | SPECIFIED | Pending Milestone 2/5 |
| 17 | Gameplay Systems (19 Modules) | General | `aurex-gameplay` | SPECIFIED | Pending Milestone 4 |
| 18 | Save & Persistence | General | `aurex-persistence` | SPECIFIED | Pending Milestone 1 |
| 19 | Input & Player Controller | General | `aurex-input` | SPECIFIED | Pending Milestone 2 |
| 20 | Networking & Multiplayer | General | `aurex-gameplay` | SPECIFIED | Pending Milestone 4 |
| 21 | Build & Export | General | `aurex-commands`, `aurex-runtime` | SPECIFIED | Pending Milestone 5 |
| 22 | Global World Simulation Engine | Living World | `aurex-living-world` | SPECIFIED | Pending Milestone 4 |
| 23 | Simulation LOD Engine | Living World | `aurex-core`, `aurex-living-world` | IN DEVELOPMENT | `aurex-core/tests/core_tests.rs` |
| 24 | NPC Engine | Living World | `aurex-living-world` | SPECIFIED | Pending Milestone 4 |
| 25 | NPC Brain Editor | Living World | `aurex-living-world`, `aurex-editor-ui` | SPECIFIED | Pending Milestone 4/5 |
| 26 | NPC Memory & Knowledge | Living World | `aurex-living-world` | SPECIFIED | Pending Milestone 4 |
| 27 | Faction Engine | Living World | `aurex-living-world` | SPECIFIED | Pending Milestone 4 |
| 28 | Relationship & Social Engine | Living World | `aurex-living-world` | SPECIFIED | Pending Milestone 4 |
| 29 | Population Engine | Living World | `aurex-living-world` | SPECIFIED | Pending Milestone 4 |
| 30 | Creature & Monster Editor | Living World | `aurex-living-world`, `aurex-editor-ui` | SPECIFIED | Pending Milestone 4/5 |
| 31 | Procedural World Generation | Living World | `aurex-world` | SPECIFIED | Pending Milestone 4 |
| 32 | Discovery & Perception | Living World | `aurex-living-world` | SPECIFIED | Pending Milestone 4 |
| 33 | Offscreen Combat & Event Engine | Living World | `aurex-living-world` | SPECIFIED | Pending Milestone 4 |
| 34 | Economy & Resource Simulation | Living World | `aurex-living-world`, `aurex-gameplay` | SPECIFIED | Pending Milestone 4 |
| 35 | Dynamic Settlement Engine | Living World | `aurex-living-world` | SPECIFIED | Pending Milestone 4 |
| 36 | World Observer | Living World | `aurex-editor-ui`, `aurex-living-world` | SPECIFIED | Pending Milestone 5 |
| 37 | Native MCP Server | AI-Native | `apps/aurex-mcp` | SPECIFIED | Pending Milestone 5 |
| 38 | Native CLI | AI-Native | `apps/aurex-cli` | SPECIFIED | Pending Milestone 5 |
| 39 | Engine API & Rust SDK | AI-Native | `aurex-sdk`, `aurex-commands` | IN DEVELOPMENT | `crates/aurex-sdk/src/lib.rs` |
| 40 | AI Agent Orchestration | AI-Native | `aurex-commands`, `aurex-editor-ui` | SPECIFIED | Pending Milestone 1/5 |
| 41 | AI-readable Architecture | AI-Native | `schemas/`, `docs/` | IN DEVELOPMENT | `schemas/` initialized |
| 42 | Performance Engine | Performance | `aurex-profiler`, `aurex-rendering` | SPECIFIED | Pending Milestone 1/2 |
| 43 | Adaptive Performance | Performance | `aurex-profiler` | SPECIFIED | Pending Milestone 1 |
| 44 | Profiler & Benchmarks | Performance | `aurex-profiler`, `benchmarks/` | SPECIFIED | Pending Milestone 1/6 |
| 45 | Native Plugin Engine | Extension | `aurex-sdk`, `aurex-scripting` | SPECIFIED | Pending Milestone 3 |
| 46 | Modding Framework | Extension | `aurex-scripting` | SPECIFIED | Pending Milestone 3 |

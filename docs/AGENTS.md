# Aurex Engine - Multi-Agent Architecture & Module Ownership

All AI agents contributing to Aurex Engine MUST read `REJECTED-PATTERNS.md` and `DEVELOPMENT_RULES.md` before editing files.

## 20 Specialist Roles Mapped to Workspace Ownership

| Role ID | Responsibility | Primary Crates / Files |
|---|---|---|
| 01 | Chief Architect, shared interfaces & integration | `aurex-core`, `aurex-commands`, `docs/ARCHITECTURE.md` |
| 02 | Core Runtime, ECS & lifecycle | `aurex-ecs`, `aurex-scene`, `apps/aurex-runtime` |
| 03 | Native GUI, design system & editor architecture | `aurex-editor-ui`, `apps/aurex-editor` |
| 04 | Rendering, shaders & GPU pipeline | `aurex-rendering`, `shaders/*.wgsl` |
| 05 | Asset Manager, Blender import & asset streaming | `aurex-assets` |
| 06 | Physics, collision & destruction | `aurex-physics` |
| 07 | Animation, skeletons & character systems | `aurex-animation` |
| 08 | Audio, spatial sound & bus mixing | `aurex-audio` |
| 09 | Rust scripting, SDK & custom components | `aurex-sdk`, `aurex-scripting` |
| 10 | Visual Scripting & Universal Blueprints | `aurex-scripting` (blueprint), `aurex-editor-ui` |
| 11 | Terrain, World Editor & world generation | `aurex-world` |
| 12 | Global Simulation, Simulation LOD & streaming | `aurex-living-world` |
| 13 | NPC Engine, Brain Editor, perception & memories | `aurex-living-world` (npc, brain, perception) |
| 14 | Factions, relationships & populations | `aurex-living-world` (factions, relationships, population) |
| 15 | Gameplay modules, combat, crafting & progression | `aurex-gameplay` |
| 16 | Persistence, save system & SQLite+Zstd DBs | `aurex-persistence` |
| 17 | MCP, CLI, API & AI-native integration | `aurex-commands`, `apps/aurex-cli`, `apps/aurex-mcp` |
| 18 | Plugins, modding, networking & export | `aurex-scripting` (plugins/mods), `aurex-gameplay` (net) |
| 19 | Performance, profiler & benchmarking | `aurex-profiler`, `apps/aurex-cli` |
| 20 | QA, integration tests, security & release validation | `crates/aurex-acceptance/`, `AI_RULES/reports/` |

## Concurrency & Build Serialization Rules

1. Never spawn more than 3 parallel subagents on a 16 GB RAM host.
2. Assign strictly disjoint crate directories per active subagent.
3. Serialize all Cargo invocations using `flock /tmp/aurex-cargo.lock cargo ...` so `rustc` and `mold` never compete for RAM.
4. Preserve shared contracts in `aurex-core` and `aurex-ecs`: do not create duplicate ID, transform, or command types.

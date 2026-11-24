# Aurex Engine - System Architecture

## Layer Breakdown

1. **Engine Core (`crates/aurex-core`, `crates/aurex-ecs`, `crates/aurex-project`)**
   - Persistent `EntityUuid`, `ProjectId`, `WorldId`, `AssetId`, `StructuralPartId`, `ChunkCoord`, `FactionId`.
   - `SimulationClock`, `DeterministicRng` (Xoshiro256++), `AuthorityToken`, `LodHysteresisConfig`.
   - `AurexWorld` wrapping `bevy_ecs` with `EntityIdentityMap`, `ComponentRegistry`, `PropertyValue` reflection, and `EventBus`.
2. **Storage, Assets & Scene (`crates/aurex-assets`, `crates/aurex-scene`, `crates/aurex-persistence`)**
   - glTF 2.0/GLB, OBJ, image, audio, and Blender CLI import pipeline with SHA-256 deduplication and LRU streaming budgets.
   - Multi-world/layer/chunk `WorldDocument`, nested prefabs with field overrides, `UndoRedoStack`, and isolated `PieSession`.
   - SQLite + Zstd chunk/delta save database with seed regeneration and versioned migrations.
3. **Engine Runtime (`crates/aurex-rendering`, `crates/aurex-physics`, `crates/aurex-animation`, `crates/aurex-audio`, `crates/aurex-input`, `crates/aurex-world`)**
   - `wgpu` 30.0 PBR 3D pipeline, shadow mapping, dynamic sky/fog, culling, LODs, particles, and offscreen PNG capture.
   - `rapier3d` rigid bodies, triggers, joints, raycast picking, vehicles, ragdolls.
   - Skeletal animation, blend trees, state machines, Two-Bone IK, character creator.
   - `rodio` 2D/3D spatial mixer with headless fallback, input mapping, terrain & deterministic WorldGenGraph.
4. **Programmability & Gameplay (`crates/aurex-sdk`, `crates/aurex-scripting`, `crates/aurex-gameplay`)**
   - Rust SDK traits, project script compilation & `rust-analyzer` integration, Universal Blueprint Graph & VM + Debugger, native plugins & mods.
   - 19 independently toggleable gameplay modules, runtime UI tree, and authoritative client/server networking.
5. **Living World (`crates/aurex-living-world`)**
   - Optional data-first world simulation (`SimLod0..3`), 34-attribute `NpcRecord`, non-omniscient perception & memory, hybrid Utility+GOAP+BT `BrainGraph` & `BrainDebugger`, factions, settlements, offscreen raids, and species/population group pooling.
6. **AI, Telemetry & Native Editor (`crates/aurex-commands`, `crates/aurex-profiler`, `crates/aurex-editor-ui`, `apps/*`)**
   - Unified `CommandEngine` driving `aurex-editor`, `aurex` CLI, and `aurex-mcp` over loopback IPC / stdio.
   - `aurex-runtime` standalone runner with zero editor/AI tooling dependencies.

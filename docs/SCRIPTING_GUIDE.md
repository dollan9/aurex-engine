# Aurex Engine - Rust Scripting & SDK Guide

## Writing Custom Game Logic
Every Aurex project with `rust_scripting = true` generates a standalone Cargo crate inside `<project_root>/scripts/` depending cleanly on `aurex-sdk`:
1. Open the **Script Editor** workspace inside `aurex-editor` or edit `<project_root>/scripts/src/*.rs` directly.
2. Enforce `#![forbid(unsafe_code)]` and error handling via `aurex_sdk` / `aurex_core::EngineResult<T>`.
3. Register custom reflected ECS components using `component.register` or `aurex_sdk::ComponentDescriptor` and attach them via `entity.add_component`.
4. Register custom Blueprint nodes via `CustomNodeRegistry::register` and custom Brain nodes via `CustomBrainRegistry`.

## Compiling & Diagnostics
- Inside the Editor: Click **Compile Scripts** in the Script Editor workspace.
- Over CLI/MCP: Execute `script.compile` or `test.run`.
- `ScriptManager::compile_project_scripts` runs `cargo check --message-format=json` and maps structured `rustc` diagnostics (`Error`, `Warning`, `Note`, file, line, column) directly into the Editor Problems tab and Script Editor diagnostics list. If `rust-analyzer` is available on the host, symbol indexing populates jump-to-definition targets cleanly without crashing when absent.

## Native Plugins & Modding
- **Plugins** implement `AurexPlugin` (`aurex-sdk`) and register components, systems, commands, Blueprint nodes, Brain nodes, and editor panels via `PluginRegistry`.
- **Mods** declare dependencies in `ModManifest` and are resolved in deterministic topological order via `ModManager` with explicit cycle and missing-dependency errors.

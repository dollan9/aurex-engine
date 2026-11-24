# Aurex Engine - Master Specification

Aurex Engine is a general-purpose, modular, AI-native 3D desktop game engine written in Rust.

## Core Design Pillars

1. **General-Purpose Programmability**: Every object in any scene is extensible via custom Rust components, custom Rust systems, Universal Blueprint visual graphs, plugins, and mods without modifying engine core crates.
2. **Native Desktop Application**: Built on `winit`, `wgpu`, and `egui` with dockable workspaces, 3D PBR viewport, gizmos, World Outliner, Inspector, Script Editor, and Project Manager. No Electron or web-browser wrapper.
3. **Data-First Living World (Optional Module)**: Supports persistent worlds simulated independently of 3D rendering using `SimLod0..3` with hysteresis, atomic authority handoff, autonomous NPCs (Utility + GOAP + Behavior Trees), memory/knowledge isolation, factions, settlements, economy, and offscreen raid resolution.
4. **AI-Native Parity**: GUI, Native CLI (`aurex`), Native MCP Server (`aurex-mcp`), and Rust SDK (`aurex-sdk`) share the unified `CommandEngine` with JSON schemas, transactions, dry-run validation, undo tokens, and audit logs.
5. **Clean Editor/Runtime Separation**: Exported standalone games package `aurex-runtime` without editor, MCP, or Drack development dependencies.

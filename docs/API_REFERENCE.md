# Aurex Engine - API Reference & Rust SDK

Every editable property, entity transform, world action, asset, Blueprint, Brain Graph, NPC, and build action flows through `CommandEngine` (`crates/aurex-commands`) and `EngineSession` (`crates/aurex-session`).

## Core Entry Points
- **`aurex_core`**: `EntityUuid`, `AssetId`, `ProjectId`, `FactionId`, `SpeciesId`, `ComponentTypeId`, `SimulationLod`, `AuthorityState`, `DeterministicRng`, `EngineError`, `EngineResult<T>`.
- **`aurex_ecs`**: `AurexWorld`, `Transform3D`, `DynamicComponents`, `ComponentRegistry`, `ComponentDescriptor`, `PropertyValue`.
- **`aurex_session`**: `EngineSession::new(ProjectManager)` wrapping `CommandContext`, `CommandEngine`, and `LiveSimulationState` (implementing `LiveCommandHooks`).
- **`aurex_sdk`**: `AurexPlugin` trait (`id`, `display_name`, `version`, `register(&mut PluginContext)`) for building external plugins and custom engine subsystems.

## Transactions, Dry-Run, Permissions, & Audit Log
- `CommandEngine::begin_transaction(&mut ctx) -> Uuid`, `commit_transaction(tx_id)`, `rollback_transaction(&mut ctx, tx_id)`.
- Setting `CommandRequest.dry_run = true` validates command registration, permission scope (`CommandPermission`), and active-project requirements without mutating ECS or disk state.
- Every execution (or rejection) records an immutable `AuditEntry` inside `CommandContext.audit_log`.

## Loopback Authenticated IPC
When `aurex-editor` launches, it binds `IpcServer::bind_loopback(IpcServer::default_endpoint_path())` on `127.0.0.1:<ephemeral_port>` and writes a per-session authentication token to `~/.local/state/aurex-engine/ipc.json`. Both `aurex --ipc` and `aurex-mcp --ipc` authenticate with this token so external tooling edits the live open editor window in real time.

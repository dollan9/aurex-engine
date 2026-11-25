# Aurex Engine - Native MCP Server Reference (`aurex-mcp`)

`aurex-mcp` implements JSON-RPC 2.0 Model Context Protocol over `stdio` (with optional `--ipc` live editor forwarding and `--self-test` verification).

## Protocol Methods
- `initialize`: Negotiates `protocolVersion` (supports `2024-11-05`, `2024-10-07`, and `latest`, counter-offering `2024-11-05` for unknown version strings), returns server capabilities (`tools`, `resources`), and server metadata.
- `tools/list`: Returns all 60 registered `CommandEngine` tools with JSON `inputSchema` definitions.
- `tools/call`: Invokes any tool locally inside `EngineSession` or forwards to the live `aurex-editor` via authenticated local loopback IPC when `--ipc` is active.
- `resources/list` & `resources/read`: Exposes `aurex://engine/commands` (JSON registry) and `aurex://engine/world` (live serialized `WorldDocument`).

## Registered MCP Tools (61 Total)
- **Engine & Performance**: `engine.status`, `engine.list_commands`, `performance.profile`
- **Batch Transactions**: `batch.execute`
- **Project**: `project.create`, `project.open`, `project.inspect`, `project.duplicate`, `project.rename`, `project.delete`, `project.validate`
- **World, Prefabs, Saves & Terrain**: `world.create`, `world.open`, `world.save`, `world.inspect`, `world.generate`, `prefab.create`, `prefab.instantiate`, `save.snapshot`, `save.restore`, `terrain.sculpt`
- **Entity & Component**: `entity.create`, `entity.delete`, `entity.duplicate`, `entity.reparent`, `entity.transform`, `entity.add_component`, `entity.remove_component`, `entity.set_property`, `entity.inspect`, `component.register`, `component.list`
- **Assets**: `asset.import`, `asset.inspect`, `asset.list`, `asset.optimize`
- **Scripting & Blueprints**: `script.create`, `script.compile`, `blueprint.create`, `blueprint.add_node`, `blueprint.connect_nodes`, `blueprint.inspect`, `test.run`
- **Editor & Viewport**: `editor.select`, `editor.undo`, `editor.redo`, `editor.viewport`
- **Runtime & Build**: `game.play`, `game.stop`, `game.build`
- **Living World & NPC Engine**: `npc.create`, `npc.configure`, `npc.inspect`, `brain.create_graph`, `brain.add_node`, `brain.connect_nodes`, `brain.inspect`, `faction.create`, `simulation.start`, `simulation.pause`, `simulation.advance`, `simulation.inspect`

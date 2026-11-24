# Aurex Engine - Native MCP Server Reference (`aurex-mcp`)

`aurex-mcp` implements JSON-RPC 2.0 Model Context Protocol over `stdio` (with optional `--ipc` live editor forwarding and `--self-test` verification).

## Protocol Methods
- `initialize`: Returns `protocolVersion: "2024-11-05"`, server capabilities (`tools`, `resources`), and server metadata.
- `tools/list`: Returns all 50 registered `CommandEngine` tools with JSON `inputSchema` definitions.
- `tools/call`: Invokes any tool locally inside `EngineSession` or forwards to the live `aurex-editor` via authenticated local loopback IPC when `--ipc` is active.
- `resources/list` & `resources/read`: Exposes `aurex://engine/commands` (JSON registry) and `aurex://engine/world` (live serialized `WorldDocument`).

## Registered MCP Tools (50 Total)
- **Engine & Performance**: `engine.status`, `engine.list_commands`, `performance.profile`
- **Project**: `project.create`, `project.open`, `project.inspect`, `project.duplicate`, `project.rename`
- **World & Terrain**: `world.create`, `world.open`, `world.save`, `world.inspect`, `world.generate`
- **Entity & Component**: `entity.create`, `entity.delete`, `entity.transform`, `entity.add_component`, `entity.remove_component`, `entity.set_property`, `entity.inspect`, `component.register`, `component.list`
- **Assets**: `asset.import`, `asset.inspect`, `asset.list`, `asset.optimize`
- **Scripting & Blueprints**: `script.create`, `script.compile`, `blueprint.create`, `blueprint.add_node`, `blueprint.connect_nodes`, `blueprint.inspect`, `test.run`
- **Editor & Viewport**: `editor.select`, `editor.undo`, `editor.redo`, `editor.viewport`
- **Runtime & Build**: `game.play`, `game.stop`, `game.build`
- **Living World & NPC Engine**: `npc.create`, `npc.configure`, `npc.inspect`, `brain.create_graph`, `brain.add_node`, `faction.create`, `simulation.start`, `simulation.pause`, `simulation.advance`, `simulation.inspect`

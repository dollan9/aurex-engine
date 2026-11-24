# Aurex Engine - Universal Visual Scripting (Blueprints) Guide

Aurex Universal Blueprints (`crates/aurex-scripting/src/blueprint.rs`) are visual node graphs usable across entities, props, doors, vehicles, puzzles, UI actions, and world events without hardcoded game rules.

## Graph Schema & Node Types
- Stored per project under `blueprints/<name>.aurex_bp.json` (`schema_version = 1`).
- **Event Entries**: `EventBeginPlay`, `EventTick`, `EventInteract`.
- **Control Flow & Logic**: `Branch`, `DelayTimer`, `CompareGreater`, `LogicAnd`, `MathAdd`, `MathMultiply`, `SetVariable`, `GetVariable`.
- **ECS & Scene Actions**: `SpawnEntity`, `DestroyEntity`, `GetTransform`, `SetTransform`, `GetComponentField`, `SetComponentField`, `EmitEvent`, `SubgraphCall`, and `CustomRust(<fn_id>)`.

## Fuel-Metered VM & Live Debugger
- `BlueprintVm::execute_event` enforces `max_steps_per_exec` (default `2048`) to prevent infinite loops from stalling the editor or runtime.
- `BlueprintDebugger` supports breakpoints (`breakpoints`), single-stepping (`single_step`), live `watch_values`, and structured execution traces (`BlueprintExecTrace`).
- Both human visual editing in the **Visual Scripting** workspace and AI manipulation via `blueprint.create`, `blueprint.add_node`, `blueprint.connect_nodes`, and `blueprint.inspect` operate on the exact same `BlueprintGraph` representation.

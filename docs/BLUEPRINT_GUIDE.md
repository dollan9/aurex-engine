# Aurex Engine - Universal Visual Scripting (Blueprints 2.0) Guide

Aurex Universal Blueprints (`crates/aurex-scripting/src/blueprint.rs`) are visual node graphs usable across entities, props, doors, vehicles, puzzles, abilities, UI actions, and world events without hardcoded game rules.

## Graph Schema & Node Types
- Stored per project under `blueprints/<name>.aurex_bp.json` (`schema_version = 1`).
- **Event Entries**: `EventBeginPlay`, `EventTick`, `EventInteract`, `EventCustom(channel)`.
- **Control Flow & Logic**: `Branch`, `Sequence`, `ForLoop` (`first_index..=last_index`, `loop_body`, `completed`), `DoOnce` (with optional `reset`), `DelayTimer`, `CompareGreater`, `LogicAnd`.
- **Math, Random & Vector Ops**: `MathAdd`, `MathSub`, `MathMultiply`, `MathDivide`, `MathLerp`, `MathClamp`, `RandomFloat`, `Vec3Add`, `Vec3Distance`.
- **Collections & Variables**: `GetVariable`, `SetVariable`, `ArrayPush`, `ArrayLen`, `MapInsert`, `MapGet`.
- **ECS, Gameplay & Effects**: `SpawnEntity`, `DestroyEntity`, `GetTransform`, `SetTransform`, `TeleportEntity`, `GetComponentField`, `SetComponentField`, `CheckAndSpendResource`, `ApplyDamage`, `PlaySoundEvent`, `SpawnParticleEffect`, `SendBlueprintMessage`, `EmitEvent`, `SubgraphCall`, and `CustomRust(<fn_id>)`.

## Fuel-Metered VM, Side-Effect Queue & Debugger
- `BlueprintVm::execute_event` enforces `max_steps_per_exec` (default `2048`) across linear flows and `ForLoop` iterations to prevent infinite loops.
- Decoupled runtime actions queue typed `BlueprintEffect` events (`PlaySound`, `SpawnParticles`, `ApplyDamage`, `ResourceSpent`) and cross-blueprint messages in `vm.message_queue`.
- `BlueprintDebugger` supports breakpoints (`breakpoints`), single-stepping (`single_step`), live `watch_values`, and structured execution traces (`BlueprintExecTrace`).
- Both human visual editing in the **Visual Scripting** workspace and AI manipulation via `blueprint.create`, `blueprint.add_node`, `blueprint.connect_nodes`, and `blueprint.inspect` operate on the exact same `BlueprintGraph` representation.

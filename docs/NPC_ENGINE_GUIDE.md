# Aurex Engine - Optional NPC Engine Guide

The NPC Engine lives in `crates/aurex-living-world` and activates only for projects that opt into `living_world = true` or `npc_engine = true` (or when NPCs are explicitly instantiated).

## Creating & Inspecting Any NPC
An NPC can represent a human explorer, trader, guard, medic, wildlife, or any custom species defined via `SpeciesDefinition`:
1. Import a rigged `.glb`/`.gltf` model via `asset.import` and spawn an entity (`entity.create`).
2. Attach autonomous identity via `npc.create` (`species`, `name`, optional `randomize: true`).
3. Configure 34+ inspectable properties (`personality` across 11 traits, 7 normalized `needs`, `skills`, `occupation`, `faction`, `inventory`, `brain_graph_id`, and `authority`) via the Inspector or `npc.configure`.
4. Read exact state and reasoning traces (`DecisionTrace`) via `npc.inspect`.

## Offline Hybrid Brain Architecture
- NPCs think continuously even at `SimLod2AbstractData` without loading 3D meshes, skeletons, or colliders.
- `BrainGraph` combines Utility Scoring, Goal-Oriented Action Planning (`Utility`, `GoapAction`), sensory inputs (`Vision`, `Hearing`, `Perception`, `Memory`, `Needs`, `Relationships`), behaviors (`Flee`, `Attack`, `Trade`, `Build`, `GatherResources`, `Wander`), and extensible `CustomRustLogic` nodes.
- Every brain evaluation updates `npc.last_decision` (`chosen_action`, `utility_scores`, `reasoning_steps`, `sim_tick`) for full transparency in the **World Observer** and **Brain Editor** workspaces.

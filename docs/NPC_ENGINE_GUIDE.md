# Aurex Engine - Optional NPC Engine Guide

The NPC Engine lives in `crates/aurex-living-world` and activates only for projects that opt into `living_world = true` or `npc_engine = true` (or when NPCs are explicitly instantiated).

## Creating & Inspecting Any NPC
An NPC can represent a human explorer, trader, guard, medic, wildlife, or any custom species defined via `SpeciesDefinition`:
1. Import a rigged `.glb`/`.gltf` model via `asset.import` and spawn an entity (`entity.create`).
2. Attach autonomous identity via `npc.create` (`species`, `name`, optional `randomize: true`).
3. Configure 34+ inspectable properties (`personality` across 11 traits, 7 normalized `needs`, `skills`, `occupation`, `faction`, `inventory`, `brain_graph_id`, `authority`, `recruited_companion_of`, `partner`, `parents`, `children`) via the Inspector or `npc.configure`.
4. Read exact state and reasoning traces (`DecisionTrace`) via `npc.inspect`.

## Social, Companion, Dynasty & Settlement Depth (v0.2.0)
- **Earned-Trust Companions**: `LivingWorldSimulation::record_trust_interaction` logs relational deeds (`Rescued`, `Fed`, `Healed`, `GiftedItem`, `DefendedInCombat`, `Betrayed`) and grants `recruited_companion_of` once loyalty and trust thresholds are earned.
- **Partnerships, Offspring & Aging**: `form_partnership`, `spawn_offspring` (inheriting blended `PersonalityTraits` and parent/child bonds), and `advance_year_aging`.
- **Faction Succession & Caravans**: `resolve_faction_succession` promotes the highest-standing living member or splinters low-morale factions when a leader dies; `commission_caravan` dispatches `TradeCaravan` convoys that move deterministically along settlement routes and die permanently if all traders perish.
- **Dormant Sleeper Awakening**: `awaken_dormant_in_building` converts dormant building occupants into persistent `NpcRecord`s while preserving `cleared == true` permanence once cleared.

## Offline Hybrid Brain & Parallel LOD Simulation
- NPCs think continuously at `SimLod2AbstractData` without 3D meshes or colliders, using LOD-staggered cadences (`1/4/16` ticks) and deterministic `rayon` parallel evaluation.
- `BrainGraph` nodes and edges are editable in the **Brain Editor** workspace or via `brain.create_graph`, `brain.add_node`, `brain.connect_nodes`, and `brain.inspect`.

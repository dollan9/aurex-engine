# Aurex Engine - Global Simulation & Simulation LOD Architecture

## Single-Authority Invariant
Every entity carries one immutable `EntityUuid`. Authority resides strictly in one owner at a time (`AuthorityState::ActiveRuntime3D` inside `AurexWorld` vs background simulation data in `LivingWorldSimulation`), transferring cleanly with zero entity duplication.

## 4-Tier Simulation LOD
- **`SimLod0Full3D`**: Active 3D ECS entity with meshes, Rapier physics colliders, animation state, and fine-grained AI.
- **`SimLod1Reduced`**: Reduced-cadence simplified spatial actor.
- **`SimLod2AbstractData`**: Pure data simulation driven by `SpatialHashGrid` (O(1) spatial queries), `PerceptionEngine`, and `BrainEvaluator`. Holds zero 3D render or physics handles.
- **`SimLod3GroupPool`**: Regional population groups (`PopulationGroup`) moving as pooled entities at sub-millisecond cost until promoted near active focus.

## Non-Omniscient Rules (`EmergentWorldRules`)
- `omniscient_player_knowledge = false` (default): Patrols walking past a quiet, concealed base emit zero `BaseDiscovered` events until actual line-of-sight (attenuated by light, fog, foliage, stealth) or decibel propagation reveals it.
- `auto_respawn_cleared_buildings = false` (default): Cleared structures stay empty unless natural population migration occurs.
- `player_centric_raids = false` (default): Multi-round offscreen raids resolve ammo, casualties, structural damage (`StructuralPartRecord`), and loot, supporting seamless mid-raid `promote_to_active_3d` conversion.

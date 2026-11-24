# Aurex Engine - Performance Baseline (Measured Hardware Benchmarks)

All measurements below were executed directly with `./target/release/aurex benchmark --all` on the target development machine.

## Test Hardware Telemetry
- **CPU**: Intel Core i9-11900K
- **GPU**: NVIDIA GeForce RTX 3080 (`10,240 MB` VRAM total)
- **RAM**: `15,846 MB` total system memory (`7,066 MB` used during v0.2.0 benchmark run)
- **OS**: CachyOS Linux (Wayland + X11 native backend)

## Living World Autonomous NPC Scaling (`SimLod2AbstractData` with LOD Cadence + Rayon)
| Active Autonomous NPCs | v0.1.0 Step (ms) | v0.2.0 Step (ms) | v0.2.0 Spawn (ms) | v0.2.0 RSS (MB) | Speedup |
|---|---|---|---|---|---|
| 100 | 0.737 | 0.118 | 0.11 | 6 | 6.2x |
| 1,000 | 9.283 | 0.556 | 1.10 | 6 | 16.7x |
| 10,000 | 141.837 | 4.748 | 12.54 | 6 | 29.9x |
| 50,000 | 989.607 | 28.976 | 70.27 | 6 | 34.1x |

## Pooled Population Groups (`SimLod3GroupPool`)
| Pooled Creatures | Group Count | v0.1.0 Step (ms) | v0.2.0 Step (ms) |
|---|---|---|---|
| 100,000 | 200 | 0.008 | 0.008 |
| 500,000 | 1,000 | 0.049 | 0.048 |

## World Persistence (`SaveEngine`: Transactional Batch SQLite WAL + Zstd)
- **Write Workload**: 64 compressed chunk deltas (4,096 B each) + 1,000 serialized entities:
  - v0.1.0: `14.16 ms` -> v0.2.0 (`upsert_entities_batch`): **`3.11 ms`** (`4.55x` speedup)
- **Load Workload**: Reopen DB + decompress and load 1,000 entities:
  - v0.1.0: `0.95 ms` -> v0.2.0: **`0.88 ms`**

## GPU Rendering & Streaming Cache
- **Hardware Instanced Batching**: `AurexGpuRenderer` uses `VertexStepMode::Instance` `ObjectInstance` vertex buffers sorted by `mesh_key`, drawing identical meshes in consolidated instanced batches (`RenderStats::instanced_batches` and `instances_drawn` verified in `acceptance_j`).
- **Asset Streaming Cache**: `AssetStreamingCache` default test budget `1,048,576 bytes` (`1 MB`) with deterministic LRU eviction of unpinned `Arc<MeshData>` entries.

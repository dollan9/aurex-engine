# Aurex Engine - Performance Baseline (Measured Hardware Benchmarks)

All measurements below were executed directly with `./target/release/aurex benchmark --all` on the target development machine.

## Test Hardware Telemetry
- **CPU**: Intel Core i9-11900K (reported CPU load during benchmark: `26.8%`)
- **GPU**: NVIDIA GeForce RTX 3080 (`10,240 MB` VRAM total)
- **RAM**: `15,846 MB` total system memory (`12,803 MB` used)
- **OS**: CachyOS Linux (Wayland + X11 native backend)

## Living World Autonomous NPC Scaling (`SimLod2AbstractData`)
| Active Autonomous NPCs | Spawn Time (ms) | Mean Step Time (ms) | Process RSS (MB) |
|---|---|---|---|
| 100 | 0.11 | 0.737 | 6 |
| 1,000 | 1.08 | 9.283 | 6 |
| 10,000 | 13.28 | 141.837 | 54 |
| 50,000 | 65.81 | 989.607 | 245 |

## Pooled Population Groups (`SimLod3GroupPool`)
| Pooled Creatures | Group Count | Mean Step Time (ms) |
|---|---|---|
| 100,000 | 200 | 0.008 |
| 500,000 | 1,000 | 0.049 |

## World Persistence (`SaveEngine`: SQLite WAL + Zstd)
- **Write Workload**: 64 compressed chunk deltas (4,096 B each) + 1,000 serialized entities: **`14.16 ms`**
- **Load Workload**: Reopen DB + decompress and load 1,000 entities: **`0.95 ms`**

## Streaming Cache
- `AssetStreamingCache` default test budget: `1,048,576 bytes` (`1 MB`), deterministic LRU eviction of unpinned `Arc<MeshData>` entries verified in `asset_tests` and `acceptance_h_performance`.

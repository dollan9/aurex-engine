#![forbid(unsafe_code)]

use crate::database::{SaveDatabase, compress_zstd, db_err, decompress_zstd, sha256_hex};
use crate::migrator::{CURRENT_SAVE_VERSION, SaveMigrator};
use crate::types::{EventRecord, SnapshotInfo, StructuralDamageRecord, WorldSaveMeta};
use aurex_core::{
    ChunkCoord, EngineError, EngineResult, EntityUuid, ErrorCode, FactionId, StructuralPartId,
    WorldId,
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotChunkRow {
    chunk_x: i32,
    chunk_z: i32,
    layer: i32,
    modified: i64,
    payload_zstd: Vec<u8>,
    sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotEntityRow {
    entity_uuid: String,
    chunk_x: i32,
    chunk_z: i32,
    payload_zstd: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotStructuralRow {
    building_uuid: String,
    part_id: i64,
    health: f64,
    destroyed: i64,
    state_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotEventRow {
    id: i64,
    sim_tick: i64,
    event_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotBundle {
    save_meta: Vec<(String, String)>,
    chunk_deltas: Vec<SnapshotChunkRow>,
    entities: Vec<SnapshotEntityRow>,
    structural_damage: Vec<SnapshotStructuralRow>,
    factions: Vec<(String, Vec<u8>)>,
    populations: Vec<(String, Vec<u8>)>,
    event_log: Vec<SnapshotEventRow>,
}

/// High-level SQLite + Zstd persistence engine supporting delta chunk storage,
/// entity state, offscreen structural damage, snapshots, and SHA-256 integrity checks.
#[derive(Debug)]
pub struct SaveEngine {
    db: SaveDatabase,
}

impl SaveEngine {
    /// Open or create a persistent save database at `path` and run schema migrations to `CURRENT_SAVE_VERSION`.
    pub fn open_or_create(path: &Path) -> EngineResult<Self> {
        let mut db = SaveDatabase::open_or_create(path)?;
        SaveMigrator::migrate(db.connection_mut())?;
        Ok(Self { db })
    }

    /// Open an ephemeral in-memory save database and initialize the v2 schema.
    pub fn open_in_memory() -> EngineResult<Self> {
        let mut db = SaveDatabase::open_in_memory()?;
        SaveMigrator::migrate(db.connection_mut())?;
        Ok(Self { db })
    }

    #[must_use]
    pub fn database(&self) -> &SaveDatabase {
        &self.db
    }

    pub fn database_mut(&mut self) -> &mut SaveDatabase {
        &mut self.db
    }

    /// Persist world metadata keys into `save_meta` inside a transaction.
    pub fn save_world_meta(&mut self, meta: &WorldSaveMeta) -> EngineResult<()> {
        let computed_sha = if meta.sha256.is_empty() {
            let canonical = format!(
                "{}:{}:{}:{}:{}:{}",
                meta.world_id,
                meta.world_seed,
                meta.generator_version,
                meta.sim_tick,
                meta.sim_seconds,
                meta.rng_state_json
            );
            sha256_hex(canonical.as_bytes())
        } else {
            meta.sha256.clone()
        };

        let version = if meta.save_format_version == 0 {
            CURRENT_SAVE_VERSION
        } else {
            meta.save_format_version
        };

        let entries: [(&str, String); 8] = [
            ("save_format_version", version.to_string()),
            ("world_id", meta.world_id.to_string()),
            ("world_seed", meta.world_seed.to_string()),
            ("generator_version", meta.generator_version.to_string()),
            ("sim_tick", meta.sim_tick.to_string()),
            ("sim_seconds", meta.sim_seconds.to_string()),
            ("rng_state_json", meta.rng_state_json.clone()),
            ("sha256", computed_sha),
        ];

        let tx = self.db.connection_mut().transaction().map_err(db_err)?;
        for (key, value) in entries {
            tx.execute(
                "INSERT INTO save_meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(())
    }

    /// Load world metadata from `save_meta`, returning `Ok(None)` if world metadata has not been saved yet.
    pub fn load_world_meta(&self) -> EngineResult<Option<WorldSaveMeta>> {
        let mut map = BTreeMap::new();
        let mut stmt = self
            .db
            .connection()
            .prepare("SELECT key, value FROM save_meta")
            .map_err(db_err)?;
        let mut rows = stmt.query([]).map_err(db_err)?;
        while let Some(row) = rows.next().map_err(db_err)? {
            let k: String = row.get(0).map_err(db_err)?;
            let v: String = row.get(1).map_err(db_err)?;
            map.insert(k, v);
        }

        let Some(world_id_str) = map.get("world_id") else {
            return Ok(None);
        };

        let world_uuid = EntityUuid::parse(world_id_str).map_err(|e| {
            EngineError::new(
                ErrorCode::ValidationFailed,
                format!("Invalid world_id UUID '{world_id_str}': {e}"),
            )
        })?;

        let save_format_version = parse_meta_num::<u32>(&map, "save_format_version")?;
        let world_seed = parse_meta_num::<u64>(&map, "world_seed")?;
        let generator_version = parse_meta_num::<u32>(&map, "generator_version")?;
        let sim_tick = parse_meta_num::<u64>(&map, "sim_tick")?;
        let sim_seconds = parse_meta_num::<f64>(&map, "sim_seconds")?;
        let rng_state_json = map
            .get("rng_state_json")
            .cloned()
            .unwrap_or_else(|| "{}".to_string());
        let sha256 = map.get("sha256").cloned().unwrap_or_default();

        Ok(Some(WorldSaveMeta {
            save_format_version,
            world_id: WorldId(world_uuid.0),
            world_seed,
            generator_version,
            sim_tick,
            sim_seconds,
            rng_state_json,
            sha256,
        }))
    }

    /// Save a compressed chunk delta with SHA-256 checksum.
    /// Chunks with `modified == false` are recorded as unmodified so procedural generation handles them on load.
    pub fn save_chunk_delta(
        &mut self,
        coord: ChunkCoord,
        modified: bool,
        data: &[u8],
    ) -> EngineResult<()> {
        let compressed = compress_zstd(data)?;
        let sha = sha256_hex(data);
        let modified_flag: i64 = if modified { 1 } else { 0 };

        self.db
            .connection()
            .execute(
                "INSERT INTO chunk_deltas (chunk_x, chunk_z, layer, modified, payload_zstd, sha256)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(chunk_x, chunk_z, layer) DO UPDATE SET
                    modified = excluded.modified,
                    payload_zstd = excluded.payload_zstd,
                    sha256 = excluded.sha256",
                params![
                    coord.x,
                    coord.z,
                    i32::from(coord.layer),
                    modified_flag,
                    compressed,
                    sha
                ],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// Load a modified chunk delta, returning `Ok(None)` for missing or unmodified chunks.
    pub fn load_chunk_delta(&self, coord: ChunkCoord) -> EngineResult<Option<Vec<u8>>> {
        let row: Option<(i64, Vec<u8>)> = self
            .db
            .connection()
            .query_row(
                "SELECT modified, payload_zstd FROM chunk_deltas
                 WHERE chunk_x = ?1 AND chunk_z = ?2 AND layer = ?3",
                params![coord.x, coord.z, i32::from(coord.layer)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_err)?;

        let Some((modified, payload_zstd)) = row else {
            return Ok(None);
        };
        if modified == 0 {
            return Ok(None);
        }

        let decoded = decompress_zstd(&payload_zstd)?;
        Ok(Some(decoded))
    }

    /// Insert or update an entity's compressed payload and spatial chunk partition coordinates.
    pub fn upsert_entity(
        &mut self,
        uuid: EntityUuid,
        chunk: ChunkCoord,
        payload: &[u8],
    ) -> EngineResult<()> {
        let compressed = compress_zstd(payload)?;
        self.db
            .connection()
            .execute(
                "INSERT INTO entities (entity_uuid, chunk_x, chunk_z, payload_zstd)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(entity_uuid) DO UPDATE SET
                    chunk_x = excluded.chunk_x,
                    chunk_z = excluded.chunk_z,
                    payload_zstd = excluded.payload_zstd",
                params![uuid.to_string(), chunk.x, chunk.z, compressed],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// Batch insert/update multiple entities inside a single SQLite transaction for high throughput.
    pub fn upsert_entities_batch(
        &mut self,
        rows: &[(EntityUuid, ChunkCoord, &[u8])],
    ) -> EngineResult<usize> {
        if rows.is_empty() {
            return Ok(0);
        }
        let mut prepared_rows = Vec::with_capacity(rows.len());
        for &(uuid, chunk, payload) in rows {
            prepared_rows.push((uuid.to_string(), chunk.x, chunk.z, compress_zstd(payload)?));
        }
        let tx = self.db.connection_mut().transaction().map_err(db_err)?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO entities (entity_uuid, chunk_x, chunk_z, payload_zstd)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(entity_uuid) DO UPDATE SET
                        chunk_x = excluded.chunk_x,
                        chunk_z = excluded.chunk_z,
                        payload_zstd = excluded.payload_zstd",
                )
                .map_err(db_err)?;
            for (uuid_str, cx, cz, compressed) in &prepared_rows {
                stmt.execute(params![uuid_str, cx, cz, compressed])
                    .map_err(db_err)?;
            }
        }
        tx.commit().map_err(db_err)?;
        Ok(prepared_rows.len())
    }

    /// Load all persisted entities currently assigned to `chunk`.
    pub fn load_entities_in_chunk(
        &self,
        chunk: ChunkCoord,
    ) -> EngineResult<Vec<(EntityUuid, Vec<u8>)>> {
        let mut stmt = self
            .db
            .connection()
            .prepare(
                "SELECT entity_uuid, payload_zstd FROM entities
                 WHERE chunk_x = ?1 AND chunk_z = ?2
                 ORDER BY entity_uuid",
            )
            .map_err(db_err)?;

        let mut rows = stmt.query(params![chunk.x, chunk.z]).map_err(db_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(db_err)? {
            let uuid_str: String = row.get(0).map_err(db_err)?;
            let compressed: Vec<u8> = row.get(1).map_err(db_err)?;
            let entity_uuid = EntityUuid::parse(&uuid_str).map_err(|e| {
                EngineError::new(
                    ErrorCode::ValidationFailed,
                    format!("Invalid entity UUID '{uuid_str}': {e}"),
                )
            })?;
            let payload = decompress_zstd(&compressed)?;
            out.push((entity_uuid, payload));
        }
        Ok(out)
    }

    /// Load every persisted entity across all chunks.
    pub fn load_all_entities(&self) -> EngineResult<Vec<(EntityUuid, ChunkCoord, Vec<u8>)>> {
        let mut stmt = self
            .db
            .connection()
            .prepare(
                "SELECT entity_uuid, chunk_x, chunk_z, payload_zstd FROM entities
                 ORDER BY entity_uuid",
            )
            .map_err(db_err)?;

        let mut rows = stmt.query([]).map_err(db_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(db_err)? {
            let uuid_str: String = row.get(0).map_err(db_err)?;
            let chunk_x: i32 = row.get(1).map_err(db_err)?;
            let chunk_z: i32 = row.get(2).map_err(db_err)?;
            let compressed: Vec<u8> = row.get(3).map_err(db_err)?;
            let entity_uuid = EntityUuid::parse(&uuid_str).map_err(|e| {
                EngineError::new(
                    ErrorCode::ValidationFailed,
                    format!("Invalid entity UUID '{uuid_str}': {e}"),
                )
            })?;
            let payload = decompress_zstd(&compressed)?;
            out.push((entity_uuid, ChunkCoord::new(chunk_x, chunk_z), payload));
        }
        Ok(out)
    }

    /// Persist structural part damage/state (e.g., door or wall state) for a building entity.
    pub fn upsert_structural_damage(
        &mut self,
        building: EntityUuid,
        part: StructuralPartId,
        health: f32,
        destroyed: bool,
        state_json: &str,
    ) -> EngineResult<()> {
        let part_i64 = i64::from_le_bytes(part.0.to_le_bytes());
        let destroyed_i64: i64 = if destroyed { 1 } else { 0 };
        self.db
            .connection()
            .execute(
                "INSERT INTO structural_damage (building_uuid, part_id, health, destroyed, state_json)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(building_uuid, part_id) DO UPDATE SET
                    health = excluded.health,
                    destroyed = excluded.destroyed,
                    state_json = excluded.state_json",
                params![
                    building.to_string(),
                    part_i64,
                    f64::from(health),
                    destroyed_i64,
                    state_json
                ],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// Load all structural part records associated with `building`.
    pub fn load_structural_damage(
        &self,
        building: EntityUuid,
    ) -> EngineResult<Vec<StructuralDamageRecord>> {
        let mut stmt = self
            .db
            .connection()
            .prepare(
                "SELECT part_id, health, destroyed, state_json FROM structural_damage
                 WHERE building_uuid = ?1
                 ORDER BY part_id",
            )
            .map_err(db_err)?;
        let mut rows = stmt.query(params![building.to_string()]).map_err(db_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(db_err)? {
            let part_raw: i64 = row.get(0).map_err(db_err)?;
            let health_f64: f64 = row.get(1).map_err(db_err)?;
            let destroyed_i64: i64 = row.get(2).map_err(db_err)?;
            let state_json: String = row.get(3).map_err(db_err)?;
            out.push(StructuralDamageRecord {
                building_uuid: building,
                part_id: StructuralPartId(u64::from_le_bytes(part_raw.to_le_bytes())),
                health: health_f64 as f32,
                destroyed: destroyed_i64 != 0,
                state_json,
            });
        }
        Ok(out)
    }

    pub fn upsert_faction(&mut self, faction_id: FactionId, payload: &[u8]) -> EngineResult<()> {
        let compressed = compress_zstd(payload)?;
        self.db
            .connection()
            .execute(
                "INSERT INTO factions (faction_id, payload_zstd) VALUES (?1, ?2)
                 ON CONFLICT(faction_id) DO UPDATE SET payload_zstd = excluded.payload_zstd",
                params![faction_id.to_string(), compressed],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub fn load_faction(&self, faction_id: FactionId) -> EngineResult<Option<Vec<u8>>> {
        let compressed: Option<Vec<u8>> = self
            .db
            .connection()
            .query_row(
                "SELECT payload_zstd FROM factions WHERE faction_id = ?1",
                params![faction_id.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?;
        match compressed {
            Some(bytes) => Ok(Some(decompress_zstd(&bytes)?)),
            None => Ok(None),
        }
    }

    pub fn upsert_population(&mut self, region_key: &str, payload: &[u8]) -> EngineResult<()> {
        let compressed = compress_zstd(payload)?;
        self.db
            .connection()
            .execute(
                "INSERT INTO populations (region_key, payload_zstd) VALUES (?1, ?2)
                 ON CONFLICT(region_key) DO UPDATE SET payload_zstd = excluded.payload_zstd",
                params![region_key, compressed],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub fn load_population(&self, region_key: &str) -> EngineResult<Option<Vec<u8>>> {
        let compressed: Option<Vec<u8>> = self
            .db
            .connection()
            .query_row(
                "SELECT payload_zstd FROM populations WHERE region_key = ?1",
                params![region_key],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?;
        match compressed {
            Some(bytes) => Ok(Some(decompress_zstd(&bytes)?)),
            None => Ok(None),
        }
    }

    pub fn append_event(&mut self, sim_tick: u64, event_json: &str) -> EngineResult<i64> {
        let tick_i64 = i64::try_from(sim_tick)
            .map_err(|_| EngineError::new(ErrorCode::ValidationFailed, "sim_tick exceeds i64"))?;
        self.db
            .connection()
            .execute(
                "INSERT INTO event_log (sim_tick, event_json) VALUES (?1, ?2)",
                params![tick_i64, event_json],
            )
            .map_err(db_err)?;
        Ok(self.db.connection().last_insert_rowid())
    }

    pub fn load_events_since(&self, min_sim_tick: u64) -> EngineResult<Vec<EventRecord>> {
        let tick_i64 = i64::try_from(min_sim_tick).map_err(|_| {
            EngineError::new(ErrorCode::ValidationFailed, "min_sim_tick exceeds i64")
        })?;
        let mut stmt = self
            .db
            .connection()
            .prepare(
                "SELECT id, sim_tick, event_json FROM event_log
                 WHERE sim_tick >= ?1
                 ORDER BY sim_tick ASC, id ASC",
            )
            .map_err(db_err)?;
        let mut rows = stmt.query(params![tick_i64]).map_err(db_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(db_err)? {
            let id: i64 = row.get(0).map_err(db_err)?;
            let tick: i64 = row.get(1).map_err(db_err)?;
            let event_json: String = row.get(2).map_err(db_err)?;
            out.push(EventRecord {
                id,
                sim_tick: u64::try_from(tick).unwrap_or(0),
                event_json,
            });
        }
        Ok(out)
    }

    /// Capture a Zstd-compressed full-world snapshot into the `snapshots` table.
    pub fn create_snapshot(
        &mut self,
        snapshot_id: &str,
        sim_tick: u64,
    ) -> EngineResult<SnapshotInfo> {
        let bundle = self.collect_snapshot_bundle()?;
        let serialized = serialize_snapshot_bundle(&bundle)?;
        let compressed = compress_zstd(&serialized)?;
        let created_unix_secs = current_unix_secs();

        let created_i64 = i64::try_from(created_unix_secs)
            .map_err(|_| EngineError::new(ErrorCode::ValidationFailed, "Timestamp exceeds i64"))?;
        let tick_i64 = i64::try_from(sim_tick)
            .map_err(|_| EngineError::new(ErrorCode::ValidationFailed, "sim_tick exceeds i64"))?;

        self.db
            .connection()
            .execute(
                "INSERT INTO snapshots (snapshot_id, created_unix_secs, sim_tick, payload_zstd)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(snapshot_id) DO UPDATE SET
                    created_unix_secs = excluded.created_unix_secs,
                    sim_tick = excluded.sim_tick,
                    payload_zstd = excluded.payload_zstd",
                params![snapshot_id, created_i64, tick_i64, compressed],
            )
            .map_err(db_err)?;

        Ok(SnapshotInfo {
            snapshot_id: snapshot_id.to_string(),
            created_unix_secs,
            sim_tick,
            compressed_bytes: compressed.len(),
        })
    }

    /// Restore all world state tables from a previously saved snapshot inside a single transaction.
    pub fn restore_snapshot(&mut self, snapshot_id: &str) -> EngineResult<()> {
        let compressed: Option<Vec<u8>> = self
            .db
            .connection()
            .query_row(
                "SELECT payload_zstd FROM snapshots WHERE snapshot_id = ?1",
                params![snapshot_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?;

        let compressed = compressed
            .ok_or_else(|| EngineError::not_found(format!("Snapshot '{snapshot_id}' not found")))?;
        let raw = decompress_zstd(&compressed)?;
        let bundle = deserialize_snapshot_bundle(&raw)?;

        let tx = self.db.connection_mut().transaction().map_err(db_err)?;
        tx.execute_batch(
            "DELETE FROM save_meta;
             DELETE FROM chunk_deltas;
             DELETE FROM entities;
             DELETE FROM structural_damage;
             DELETE FROM factions;
             DELETE FROM populations;
             DELETE FROM event_log;",
        )
        .map_err(db_err)?;

        for (k, v) in bundle.save_meta {
            tx.execute(
                "INSERT INTO save_meta (key, value) VALUES (?1, ?2)",
                params![k, v],
            )
            .map_err(db_err)?;
        }
        for c in bundle.chunk_deltas {
            tx.execute(
                "INSERT INTO chunk_deltas (chunk_x, chunk_z, layer, modified, payload_zstd, sha256)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    c.chunk_x,
                    c.chunk_z,
                    c.layer,
                    c.modified,
                    c.payload_zstd,
                    c.sha256
                ],
            )
            .map_err(db_err)?;
        }
        for e in bundle.entities {
            tx.execute(
                "INSERT INTO entities (entity_uuid, chunk_x, chunk_z, payload_zstd)
                 VALUES (?1, ?2, ?3, ?4)",
                params![e.entity_uuid, e.chunk_x, e.chunk_z, e.payload_zstd],
            )
            .map_err(db_err)?;
        }
        for s in bundle.structural_damage {
            tx.execute(
                "INSERT INTO structural_damage (building_uuid, part_id, health, destroyed, state_json)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    s.building_uuid,
                    s.part_id,
                    s.health,
                    s.destroyed,
                    s.state_json
                ],
            )
            .map_err(db_err)?;
        }
        for (fid, payload) in bundle.factions {
            tx.execute(
                "INSERT INTO factions (faction_id, payload_zstd) VALUES (?1, ?2)",
                params![fid, payload],
            )
            .map_err(db_err)?;
        }
        for (region, payload) in bundle.populations {
            tx.execute(
                "INSERT INTO populations (region_key, payload_zstd) VALUES (?1, ?2)",
                params![region, payload],
            )
            .map_err(db_err)?;
        }
        for ev in bundle.event_log {
            tx.execute(
                "INSERT INTO event_log (id, sim_tick, event_json) VALUES (?1, ?2, ?3)",
                params![ev.id, ev.sim_tick, ev.event_json],
            )
            .map_err(db_err)?;
        }

        tx.commit().map_err(db_err)?;
        Ok(())
    }

    /// List all stored snapshots ordered by creation time.
    pub fn list_snapshots(&self) -> EngineResult<Vec<SnapshotInfo>> {
        let mut stmt = self
            .db
            .connection()
            .prepare(
                "SELECT snapshot_id, created_unix_secs, sim_tick, length(payload_zstd)
                 FROM snapshots ORDER BY created_unix_secs ASC, snapshot_id ASC",
            )
            .map_err(db_err)?;
        let mut rows = stmt.query([]).map_err(db_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(db_err)? {
            let snapshot_id: String = row.get(0).map_err(db_err)?;
            let created_i64: i64 = row.get(1).map_err(db_err)?;
            let tick_i64: i64 = row.get(2).map_err(db_err)?;
            let len_i64: i64 = row.get(3).map_err(db_err)?;
            out.push(SnapshotInfo {
                snapshot_id,
                created_unix_secs: u64::try_from(created_i64).unwrap_or(0),
                sim_tick: u64::try_from(tick_i64).unwrap_or(0),
                compressed_bytes: usize::try_from(len_i64).unwrap_or(0),
            });
        }
        Ok(out)
    }

    /// Recompute SHA-256 checksums across all stored chunk deltas to detect corruption or tampering.
    pub fn verify_integrity(&self) -> EngineResult<bool> {
        let mut stmt = self
            .db
            .connection()
            .prepare("SELECT payload_zstd, sha256 FROM chunk_deltas")
            .map_err(db_err)?;
        let mut rows = stmt.query([]).map_err(db_err)?;
        while let Some(row) = rows.next().map_err(db_err)? {
            let payload_zstd: Vec<u8> = row.get(0).map_err(db_err)?;
            let expected_sha: String = row.get(1).map_err(db_err)?;
            let Ok(decoded) = decompress_zstd(&payload_zstd) else {
                return Ok(false);
            };
            if sha256_hex(&decoded) != expected_sha {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn collect_snapshot_bundle(&self) -> EngineResult<SnapshotBundle> {
        let conn = self.db.connection();

        let mut save_meta = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT key, value FROM save_meta ORDER BY key")
                .map_err(db_err)?;
            let mut rows = stmt.query([]).map_err(db_err)?;
            while let Some(row) = rows.next().map_err(db_err)? {
                save_meta.push((row.get(0).map_err(db_err)?, row.get(1).map_err(db_err)?));
            }
        }

        let mut chunk_deltas = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT chunk_x, chunk_z, layer, modified, payload_zstd, sha256
                     FROM chunk_deltas",
                )
                .map_err(db_err)?;
            let mut rows = stmt.query([]).map_err(db_err)?;
            while let Some(row) = rows.next().map_err(db_err)? {
                chunk_deltas.push(SnapshotChunkRow {
                    chunk_x: row.get(0).map_err(db_err)?,
                    chunk_z: row.get(1).map_err(db_err)?,
                    layer: row.get(2).map_err(db_err)?,
                    modified: row.get(3).map_err(db_err)?,
                    payload_zstd: row.get(4).map_err(db_err)?,
                    sha256: row.get(5).map_err(db_err)?,
                });
            }
        }

        let mut entities = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT entity_uuid, chunk_x, chunk_z, payload_zstd FROM entities")
                .map_err(db_err)?;
            let mut rows = stmt.query([]).map_err(db_err)?;
            while let Some(row) = rows.next().map_err(db_err)? {
                entities.push(SnapshotEntityRow {
                    entity_uuid: row.get(0).map_err(db_err)?,
                    chunk_x: row.get(1).map_err(db_err)?,
                    chunk_z: row.get(2).map_err(db_err)?,
                    payload_zstd: row.get(3).map_err(db_err)?,
                });
            }
        }

        let mut structural_damage = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT building_uuid, part_id, health, destroyed, state_json
                     FROM structural_damage",
                )
                .map_err(db_err)?;
            let mut rows = stmt.query([]).map_err(db_err)?;
            while let Some(row) = rows.next().map_err(db_err)? {
                structural_damage.push(SnapshotStructuralRow {
                    building_uuid: row.get(0).map_err(db_err)?,
                    part_id: row.get(1).map_err(db_err)?,
                    health: row.get(2).map_err(db_err)?,
                    destroyed: row.get(3).map_err(db_err)?,
                    state_json: row.get(4).map_err(db_err)?,
                });
            }
        }

        let mut factions = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT faction_id, payload_zstd FROM factions")
                .map_err(db_err)?;
            let mut rows = stmt.query([]).map_err(db_err)?;
            while let Some(row) = rows.next().map_err(db_err)? {
                factions.push((row.get(0).map_err(db_err)?, row.get(1).map_err(db_err)?));
            }
        }

        let mut populations = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT region_key, payload_zstd FROM populations")
                .map_err(db_err)?;
            let mut rows = stmt.query([]).map_err(db_err)?;
            while let Some(row) = rows.next().map_err(db_err)? {
                populations.push((row.get(0).map_err(db_err)?, row.get(1).map_err(db_err)?));
            }
        }

        let mut event_log = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT id, sim_tick, event_json FROM event_log")
                .map_err(db_err)?;
            let mut rows = stmt.query([]).map_err(db_err)?;
            while let Some(row) = rows.next().map_err(db_err)? {
                event_log.push(SnapshotEventRow {
                    id: row.get(0).map_err(db_err)?,
                    sim_tick: row.get(1).map_err(db_err)?,
                    event_json: row.get(2).map_err(db_err)?,
                });
            }
        }

        Ok(SnapshotBundle {
            save_meta,
            chunk_deltas,
            entities,
            structural_damage,
            factions,
            populations,
            event_log,
        })
    }
}

fn parse_meta_num<T: std::str::FromStr>(
    map: &BTreeMap<String, String>,
    key: &str,
) -> EngineResult<T>
where
    <T as std::str::FromStr>::Err: std::fmt::Display,
{
    let raw = map
        .get(key)
        .ok_or_else(|| EngineError::not_found(format!("Missing save_meta key '{key}'")))?;
    raw.parse::<T>().map_err(|e| {
        EngineError::new(
            ErrorCode::ValidationFailed,
            format!("Invalid save_meta '{key}' value '{raw}': {e}"),
        )
    })
}

fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Magic header identifying the F05 raw-BLOB snapshot bundle format.
const SNAPSHOT_BUNDLE_MAGIC: u32 = 0x444F5253;
/// Bundle format version handled by this implementation.
const SNAPSHOT_BUNDLE_VERSION: u32 = 1;
/// First byte of a legacy serde_json-encoded snapshot bundle, used for format detection.
const LEGACY_JSON_BUNDLE_FIRST_BYTE: u8 = b'{';

fn write_u32(buf: &mut Vec<u8>, value: u32) -> EngineResult<()> {
    buf.extend_from_slice(&value.to_le_bytes());
    Ok(())
}

fn write_i32(buf: &mut Vec<u8>, value: i32) -> EngineResult<()> {
    buf.extend_from_slice(&value.to_le_bytes());
    Ok(())
}

fn write_i64(buf: &mut Vec<u8>, value: i64) -> EngineResult<()> {
    buf.extend_from_slice(&value.to_le_bytes());
    Ok(())
}

fn write_f64(buf: &mut Vec<u8>, value: f64) -> EngineResult<()> {
    buf.extend_from_slice(&value.to_le_bytes());
    Ok(())
}

fn write_count(buf: &mut Vec<u8>, count: usize) -> EngineResult<()> {
    let n = u32::try_from(count).map_err(|_| {
        EngineError::new(
            ErrorCode::SerializationFailure,
            "snapshot bundle section too large",
        )
    })?;
    buf.extend_from_slice(&n.to_le_bytes());
    Ok(())
}

fn write_len_prefixed_bytes(buf: &mut Vec<u8>, bytes: &[u8]) -> EngineResult<()> {
    let len = u32::try_from(bytes.len()).map_err(|_| {
        EngineError::new(
            ErrorCode::SerializationFailure,
            "snapshot payload exceeds u32::MAX bytes",
        )
    })?;
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(bytes);
    Ok(())
}

fn write_len_prefixed_str(buf: &mut Vec<u8>, text: &str) -> EngineResult<()> {
    write_len_prefixed_bytes(buf, text.as_bytes())
}

/// Serializes a `SnapshotBundle` into a compact binary buffer where every
/// `payload_zstd` field is stored as raw bytes (length-prefixed) instead of
/// being JSON-encoded into an array of numbers.
fn serialize_snapshot_bundle(bundle: &SnapshotBundle) -> EngineResult<Vec<u8>> {
    let mut buf = Vec::new();
    write_u32(&mut buf, SNAPSHOT_BUNDLE_MAGIC)?;
    write_u32(&mut buf, SNAPSHOT_BUNDLE_VERSION)?;

    write_count(&mut buf, bundle.save_meta.len())?;
    for (key, value) in &bundle.save_meta {
        write_len_prefixed_str(&mut buf, key)?;
        write_len_prefixed_str(&mut buf, value)?;
    }

    write_count(&mut buf, bundle.chunk_deltas.len())?;
    for chunk in &bundle.chunk_deltas {
        write_i32(&mut buf, chunk.chunk_x)?;
        write_i32(&mut buf, chunk.chunk_z)?;
        write_i32(&mut buf, chunk.layer)?;
        write_i64(&mut buf, chunk.modified)?;
        write_len_prefixed_bytes(&mut buf, &chunk.payload_zstd)?;
        write_len_prefixed_str(&mut buf, &chunk.sha256)?;
    }

    write_count(&mut buf, bundle.entities.len())?;
    for entity in &bundle.entities {
        write_len_prefixed_str(&mut buf, &entity.entity_uuid)?;
        write_i32(&mut buf, entity.chunk_x)?;
        write_i32(&mut buf, entity.chunk_z)?;
        write_len_prefixed_bytes(&mut buf, &entity.payload_zstd)?;
    }

    write_count(&mut buf, bundle.structural_damage.len())?;
    for damage in &bundle.structural_damage {
        write_len_prefixed_str(&mut buf, &damage.building_uuid)?;
        write_i64(&mut buf, damage.part_id)?;
        write_f64(&mut buf, damage.health)?;
        write_i64(&mut buf, damage.destroyed)?;
        write_len_prefixed_str(&mut buf, &damage.state_json)?;
    }

    write_count(&mut buf, bundle.factions.len())?;
    for (faction_id, payload) in &bundle.factions {
        write_len_prefixed_str(&mut buf, faction_id)?;
        write_len_prefixed_bytes(&mut buf, payload)?;
    }

    write_count(&mut buf, bundle.populations.len())?;
    for (region, payload) in &bundle.populations {
        write_len_prefixed_str(&mut buf, region)?;
        write_len_prefixed_bytes(&mut buf, payload)?;
    }

    write_count(&mut buf, bundle.event_log.len())?;
    for event in &bundle.event_log {
        write_i64(&mut buf, event.id)?;
        write_i64(&mut buf, event.sim_tick)?;
        write_len_prefixed_str(&mut buf, &event.event_json)?;
    }

    Ok(buf)
}

/// Cursor over a raw snapshot bundle buffer with bounds-checked reads.
struct BundleCursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BundleCursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, count: usize) -> EngineResult<&'a [u8]> {
        let end = self.pos.checked_add(count).ok_or_else(|| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                "snapshot bundle length overflow",
            )
        })?;
        if end > self.data.len() {
            return Err(EngineError::new(
                ErrorCode::SerializationFailure,
                "snapshot bundle truncated",
            ));
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u32(&mut self) -> EngineResult<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_i32(&mut self) -> EngineResult<i32> {
        let bytes = self.take(4)?;
        Ok(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_i64(&mut self) -> EngineResult<i64> {
        let bytes = self.take(8)?;
        Ok(i64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn read_f64(&mut self) -> EngineResult<f64> {
        let bytes = self.take(8)?;
        Ok(f64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn read_len_prefixed_bytes(&mut self) -> EngineResult<Vec<u8>> {
        let len = self.read_u32()? as usize;
        self.take(len).map(|slice| slice.to_vec())
    }

    fn read_len_prefixed_str(&mut self) -> EngineResult<String> {
        let bytes = self.read_len_prefixed_bytes()?;
        String::from_utf8(bytes).map_err(|_| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                "snapshot bundle contains invalid UTF-8 text",
            )
        })
    }
}

/// Deserializes a snapshot bundle buffer.
///
/// Accepts both the F05 raw-BLOB binary bundle and the legacy serde_json bundle
/// (detected by a leading `{` byte) so snapshots written before F05 still restore.
fn deserialize_snapshot_bundle(raw: &[u8]) -> EngineResult<SnapshotBundle> {
    if raw.first() == Some(&LEGACY_JSON_BUNDLE_FIRST_BYTE) {
        return serde_json::from_slice(raw).map_err(|e| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                format!("Failed to parse legacy JSON snapshot bundle: {e}"),
            )
        });
    }

    let mut cursor = BundleCursor::new(raw);
    let magic = cursor.read_u32()?;
    if magic != SNAPSHOT_BUNDLE_MAGIC {
        return Err(EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Unknown snapshot bundle magic 0x{magic:08X}"),
        ));
    }
    let version = cursor.read_u32()?;
    if version != SNAPSHOT_BUNDLE_VERSION {
        return Err(EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Unsupported snapshot bundle version {version}"),
        ));
    }

    let mut save_meta = Vec::new();
    for _ in 0..cursor.read_u32()? as usize {
        save_meta.push((
            cursor.read_len_prefixed_str()?,
            cursor.read_len_prefixed_str()?,
        ));
    }

    let mut chunk_deltas = Vec::new();
    for _ in 0..cursor.read_u32()? as usize {
        chunk_deltas.push(SnapshotChunkRow {
            chunk_x: cursor.read_i32()?,
            chunk_z: cursor.read_i32()?,
            layer: cursor.read_i32()?,
            modified: cursor.read_i64()?,
            payload_zstd: cursor.read_len_prefixed_bytes()?,
            sha256: cursor.read_len_prefixed_str()?,
        });
    }

    let mut entities = Vec::new();
    for _ in 0..cursor.read_u32()? as usize {
        entities.push(SnapshotEntityRow {
            entity_uuid: cursor.read_len_prefixed_str()?,
            chunk_x: cursor.read_i32()?,
            chunk_z: cursor.read_i32()?,
            payload_zstd: cursor.read_len_prefixed_bytes()?,
        });
    }

    let mut structural_damage = Vec::new();
    for _ in 0..cursor.read_u32()? as usize {
        structural_damage.push(SnapshotStructuralRow {
            building_uuid: cursor.read_len_prefixed_str()?,
            part_id: cursor.read_i64()?,
            health: cursor.read_f64()?,
            destroyed: cursor.read_i64()?,
            state_json: cursor.read_len_prefixed_str()?,
        });
    }

    let mut factions = Vec::new();
    for _ in 0..cursor.read_u32()? as usize {
        factions.push((
            cursor.read_len_prefixed_str()?,
            cursor.read_len_prefixed_bytes()?,
        ));
    }

    let mut populations = Vec::new();
    for _ in 0..cursor.read_u32()? as usize {
        populations.push((
            cursor.read_len_prefixed_str()?,
            cursor.read_len_prefixed_bytes()?,
        ));
    }

    let mut event_log = Vec::new();
    for _ in 0..cursor.read_u32()? as usize {
        event_log.push(SnapshotEventRow {
            id: cursor.read_i64()?,
            sim_tick: cursor.read_i64()?,
            event_json: cursor.read_len_prefixed_str()?,
        });
    }

    Ok(SnapshotBundle {
        save_meta,
        chunk_deltas,
        entities,
        structural_damage,
        factions,
        populations,
        event_log,
    })
}

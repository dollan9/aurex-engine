#![forbid(unsafe_code)]

use aurex_core::{
    ChunkCoord, EngineError, EngineResult, EntityUuid, ErrorCode, FactionId, StructuralPartId,
    WorldId,
};
use aurex_persistence::database::{
    DEFAULT_BUSY_TIMEOUT_MS, DEFAULT_CACHE_SIZE_KIB, DEFAULT_MMAP_SIZE_BYTES,
    DEFAULT_WAL_AUTOCHECKPOINT_PAGES, compress_zstd, db_err,
};
use aurex_persistence::{CURRENT_SAVE_VERSION, SaveEngine, WorldSaveMeta};
use rusqlite::{Connection, params};
use tempfile::TempDir;

#[test]
fn delta_save_door_state_and_unmodified_chunk_skip() -> EngineResult<()> {
    let dir = TempDir::new()?;
    let db_path = dir.path().join("world.aurex_save.sqlite");
    let mut engine = SaveEngine::open_or_create(&db_path)?;

    let meta = WorldSaveMeta {
        save_format_version: CURRENT_SAVE_VERSION,
        world_id: WorldId::new(),
        world_seed: 42_1337,
        generator_version: 3,
        sim_tick: 1200,
        sim_seconds: 20.0,
        rng_state_json: r#"{"state":987654321}"#.to_string(),
        sha256: String::new(),
    };
    engine.save_world_meta(&meta)?;
    let loaded_meta = engine
        .load_world_meta()?
        .ok_or_else(|| EngineError::not_found("Missing saved world meta"))?;
    assert_eq!(loaded_meta.world_seed, 42_1337);
    assert_eq!(loaded_meta.save_format_version, CURRENT_SAVE_VERSION);
    assert!(!loaded_meta.sha256.is_empty());

    // Unmodified chunk should return None so procedural regen handles it
    let untouched_chunk = ChunkCoord::new(5, -3);
    engine.save_chunk_delta(untouched_chunk, false, b"baseline_procedural_hash")?;
    assert!(engine.load_chunk_delta(untouched_chunk)?.is_none());

    // Modified chunk with Zstd compression roundtrip
    let building_chunk = ChunkCoord::new(1, 2);
    let mut repetitive_chunk_payload = Vec::with_capacity(4096);
    for i in 0..1024u32 {
        repetitive_chunk_payload.extend_from_slice(&(i % 4).to_le_bytes());
    }
    engine.save_chunk_delta(building_chunk, true, &repetitive_chunk_payload)?;

    let stored_compressed_len: usize = engine
        .database()
        .connection()
        .query_row(
            "SELECT length(payload_zstd) FROM chunk_deltas WHERE chunk_x = 1 AND chunk_z = 2",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map_err(db_err)
        .and_then(|n| {
            usize::try_from(n).map_err(|_| EngineError::validation("Negative blob length"))
        })?;
    assert!(stored_compressed_len < repetitive_chunk_payload.len());

    let loaded_chunk = engine
        .load_chunk_delta(building_chunk)?
        .ok_or_else(|| EngineError::not_found("Expected modified chunk delta"))?;
    assert_eq!(loaded_chunk, repetitive_chunk_payload);

    // Update 1 door structural state without touching unrelated chunks
    let building_id = EntityUuid::from_seed_and_index(meta.world_seed, 7);
    let door_part = StructuralPartId::from_building_and_slot(building_id, 0, "front_door");
    engine.upsert_structural_damage(
        building_id,
        door_part,
        100.0,
        false,
        r#"{"open":true,"locked":false}"#,
    )?;

    // Unrelated chunk remains untouched
    assert!(engine.load_chunk_delta(untouched_chunk)?.is_none());

    // Door state persisted
    let parts = engine.load_structural_damage(building_id)?;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].part_id, door_part);
    assert!(!parts[0].destroyed);
    assert_eq!(parts[0].state_json, r#"{"open":true,"locked":false}"#);

    // Entities, factions, populations, event log
    let ent_id = EntityUuid::new();
    engine.upsert_entity(ent_id, building_chunk, br#"{"name":"Guard"}"#)?;
    assert_eq!(engine.load_entities_in_chunk(building_chunk)?.len(), 1);
    assert_eq!(engine.load_all_entities()?.len(), 1);

    let faction_id = FactionId::new();
    engine.upsert_faction(faction_id, br#"{"name":"Rangers","rep":10}"#)?;
    assert_eq!(
        engine.load_faction(faction_id)?.as_deref(),
        Some(br#"{"name":"Rangers","rep":10}"#.as_slice())
    );

    engine.upsert_population("north_valley", br#"{"count":42}"#)?;
    assert_eq!(
        engine.load_population("north_valley")?.as_deref(),
        Some(br#"{"count":42}"#.as_slice())
    );

    let ev_id = engine.append_event(1205, r#"{"type":"door_opened"}"#)?;
    assert!(ev_id > 0);
    assert_eq!(engine.load_events_since(1200)?.len(), 1);

    assert!(engine.verify_integrity()?);
    Ok(())
}

#[test]
fn sha256_integrity_detects_tampering() -> EngineResult<()> {
    let dir = TempDir::new()?;
    let db_path = dir.path().join("integrity.sqlite");
    let mut engine = SaveEngine::open_or_create(&db_path)?;

    let coord = ChunkCoord::new(0, 0);
    engine.save_chunk_delta(coord, true, b"authentic chunk data")?;
    assert!(engine.verify_integrity()?);

    // Tamper with stored sha256 checksum
    engine
        .database_mut()
        .connection()
        .execute(
            "UPDATE chunk_deltas SET sha256 = '0000deadbeef' WHERE chunk_x = 0 AND chunk_z = 0",
            [],
        )
        .map_err(db_err)?;
    assert!(!engine.verify_integrity()?);

    // Fix checksum, tamper with compressed blob so Zstd decode fails
    engine.save_chunk_delta(coord, true, b"authentic chunk data")?;
    assert!(engine.verify_integrity()?);
    engine
        .database_mut()
        .connection()
        .execute(
            "UPDATE chunk_deltas SET payload_zstd = X'DEADBEEF' WHERE chunk_x = 0 AND chunk_z = 0",
            [],
        )
        .map_err(db_err)?;
    assert!(!engine.verify_integrity()?);

    Ok(())
}

#[test]
fn snapshot_and_restore_rolls_back_world_state() -> EngineResult<()> {
    let dir = TempDir::new()?;
    let db_path = dir.path().join("snapshots.sqlite");
    let mut engine = SaveEngine::open_or_create(&db_path)?;

    let chunk_a = ChunkCoord::new(0, 0);
    let building = EntityUuid::new();
    let door = StructuralPartId::from_building_and_slot(building, 1, "gate");
    let entity = EntityUuid::new();

    engine.save_chunk_delta(chunk_a, true, b"state_before_raid")?;
    engine.upsert_entity(entity, chunk_a, b"entity_v1")?;
    engine.upsert_structural_damage(building, door, 100.0, false, r#"{"open":false}"#)?;

    let snap_info = engine.create_snapshot("pre_raid", 500)?;
    assert_eq!(snap_info.snapshot_id, "pre_raid");
    assert!(snap_info.compressed_bytes > 0);
    assert_eq!(engine.list_snapshots()?.len(), 1);

    // Mutate world state after snapshot
    engine.save_chunk_delta(chunk_a, true, b"state_after_destruction")?;
    engine.upsert_entity(entity, ChunkCoord::new(9, 9), b"entity_v2_moved")?;
    engine.upsert_structural_damage(
        building,
        door,
        0.0,
        true,
        r#"{"open":false,"breached":true}"#,
    )?;

    assert_eq!(
        engine.load_chunk_delta(chunk_a)?.as_deref(),
        Some(b"state_after_destruction".as_slice())
    );

    // Restore snapshot
    engine.restore_snapshot("pre_raid")?;

    assert_eq!(
        engine.load_chunk_delta(chunk_a)?.as_deref(),
        Some(b"state_before_raid".as_slice())
    );
    let entities_in_a = engine.load_entities_in_chunk(chunk_a)?;
    assert_eq!(entities_in_a.len(), 1);
    assert_eq!(entities_in_a[0].1, b"entity_v1");

    let restored_parts = engine.load_structural_damage(building)?;
    assert_eq!(restored_parts.len(), 1);
    assert!(!restored_parts[0].destroyed);
    assert_eq!(restored_parts[0].health, 100.0);
    assert!(engine.verify_integrity()?);

    // Missing snapshot returns NotFound
    let err = engine.restore_snapshot("does_not_exist");
    assert!(matches!(err, Err(e) if e.code() == ErrorCode::NotFound));

    Ok(())
}

#[test]
fn migrates_v1_database_to_v2_transactionally() -> EngineResult<()> {
    let dir = TempDir::new()?;
    let db_path = dir.path().join("legacy_v1.sqlite");

    // Create a legacy v1 schema without `layer`, without `sha256`, and without `populations`/`snapshots`
    {
        let conn = Connection::open(&db_path).map_err(db_err)?;
        conn.execute_batch(
            "CREATE TABLE save_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO save_meta (key, value) VALUES ('save_format_version', '1');
             CREATE TABLE chunk_deltas (
                 chunk_x INTEGER NOT NULL,
                 chunk_z INTEGER NOT NULL,
                 modified INTEGER NOT NULL,
                 payload_zstd BLOB NOT NULL,
                 PRIMARY KEY (chunk_x, chunk_z)
             );
             CREATE TABLE entities (
                 entity_uuid TEXT PRIMARY KEY,
                 chunk_x INTEGER NOT NULL,
                 chunk_z INTEGER NOT NULL,
                 payload_zstd BLOB NOT NULL
             );
             CREATE TABLE structural_damage (
                 building_uuid TEXT NOT NULL,
                 part_id INTEGER NOT NULL,
                 health REAL NOT NULL,
                 destroyed INTEGER NOT NULL,
                 state_json TEXT NOT NULL,
                 PRIMARY KEY (building_uuid, part_id)
             );
             CREATE TABLE factions (
                 faction_id TEXT PRIMARY KEY,
                 payload_zstd BLOB NOT NULL
             );
             CREATE TABLE event_log (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 sim_tick INTEGER NOT NULL,
                 event_json TEXT NOT NULL
             );",
        )
        .map_err(db_err)?;

        let compressed = compress_zstd(b"legacy_v1_chunk_bytes")?;
        conn.execute(
            "INSERT INTO chunk_deltas (chunk_x, chunk_z, modified, payload_zstd) VALUES (?1, ?2, ?3, ?4)",
            params![3, -4, 1, compressed],
        )
        .map_err(db_err)?;
    }

    // Open through SaveEngine -> triggers v1 -> v2 migration
    let mut engine = SaveEngine::open_or_create(&db_path)?;

    let version_str: String = engine
        .database()
        .connection()
        .query_row(
            "SELECT value FROM save_meta WHERE key = 'save_format_version'",
            [],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    assert_eq!(version_str, CURRENT_SAVE_VERSION.to_string());

    // Legacy chunk data preserved and backfilled with SHA-256
    let legacy_data = engine
        .load_chunk_delta(ChunkCoord::new(3, -4))?
        .ok_or_else(|| EngineError::not_found("Migrated v1 chunk missing"))?;
    assert_eq!(legacy_data, b"legacy_v1_chunk_bytes");
    assert!(engine.verify_integrity()?);

    // New v2 tables (`populations` & `snapshots`) are operational
    engine.upsert_population("south_coast", b"pop_data")?;
    assert_eq!(
        engine.load_population("south_coast")?.as_deref(),
        Some(b"pop_data".as_slice())
    );
    let snap = engine.create_snapshot("post_migration", 10)?;
    assert_eq!(snap.snapshot_id, "post_migration");

    Ok(())
}

#[test]
fn wal_pragmas_and_event_log_tick_index_are_configured() -> EngineResult<()> {
    let dir = TempDir::new()?;
    let db_path = dir.path().join("wal_tuning.sqlite");
    let mut engine = SaveEngine::open_or_create(&db_path)?;
    let conn = engine.database().connection();

    let journal_mode: String = conn
        .query_row("PRAGMA journal_mode;", [], |r| r.get(0))
        .map_err(db_err)?;
    assert_eq!(journal_mode.to_ascii_lowercase(), "wal");

    let synchronous: i64 = conn
        .query_row("PRAGMA synchronous;", [], |r| r.get(0))
        .map_err(db_err)?;
    assert_eq!(synchronous, 1, "expected synchronous = NORMAL (1)");

    let foreign_keys: i64 = conn
        .query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
        .map_err(db_err)?;
    assert_eq!(foreign_keys, 1, "expected foreign_keys = ON (1)");

    let busy_timeout: i64 = conn
        .query_row("PRAGMA busy_timeout;", [], |r| r.get(0))
        .map_err(db_err)?;
    assert_eq!(busy_timeout, DEFAULT_BUSY_TIMEOUT_MS);

    let cache_size: i64 = conn
        .query_row("PRAGMA cache_size;", [], |r| r.get(0))
        .map_err(db_err)?;
    assert_eq!(cache_size, DEFAULT_CACHE_SIZE_KIB);

    let mmap_size: i64 = conn
        .query_row("PRAGMA mmap_size;", [], |r| r.get(0))
        .map_err(db_err)?;
    assert_eq!(mmap_size, DEFAULT_MMAP_SIZE_BYTES);

    let temp_store: i64 = conn
        .query_row("PRAGMA temp_store;", [], |r| r.get(0))
        .map_err(db_err)?;
    assert_eq!(temp_store, 2, "expected temp_store = MEMORY (2)");

    let wal_autocheckpoint: i64 = conn
        .query_row("PRAGMA wal_autocheckpoint;", [], |r| r.get(0))
        .map_err(db_err)?;
    assert_eq!(wal_autocheckpoint, DEFAULT_WAL_AUTOCHECKPOINT_PAGES);

    // Verify idx_event_log_sim_tick exists on event_log
    let index_exists: bool = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM sqlite_master
                WHERE type = 'index' AND name = 'idx_event_log_sim_tick' AND tbl_name = 'event_log'
             )",
            [],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    assert!(index_exists, "idx_event_log_sim_tick must exist");

    // Seed events across ticks and verify EXPLAIN QUERY PLAN uses the index instead of a full scan
    for tick in [5u64, 10, 25, 100, 250, 500] {
        let _ = engine.append_event(tick, &format!(r#"{{"tick":{tick}}}"#))?;
    }
    let mut plan_details = Vec::new();
    {
        let mut stmt = engine
            .database()
            .connection()
            .prepare(
                "EXPLAIN QUERY PLAN
                 SELECT id, sim_tick, event_json FROM event_log
                 WHERE sim_tick >= ?1
                 ORDER BY sim_tick ASC, id ASC",
            )
            .map_err(db_err)?;
        let mut rows = stmt.query(params![100i64]).map_err(db_err)?;
        while let Some(row) = rows.next().map_err(db_err)? {
            let detail: String = row.get(3).map_err(db_err)?;
            plan_details.push(detail);
        }
    }
    assert!(
        plan_details
            .iter()
            .any(|d| d.contains("idx_event_log_sim_tick")),
        "expected tick-range query plan to use idx_event_log_sim_tick, got: {plan_details:?}"
    );

    // Dropping the index on an existing v2 DB and reopening must recreate it transparently
    engine
        .database()
        .connection()
        .execute_batch("DROP INDEX idx_event_log_sim_tick;")
        .map_err(db_err)?;
    drop(engine);

    let reopened = SaveEngine::open_or_create(&db_path)?;
    let recreated: bool = reopened
        .database()
        .connection()
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM sqlite_master
                WHERE type = 'index' AND name = 'idx_event_log_sim_tick' AND tbl_name = 'event_log'
             )",
            [],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    assert!(
        recreated,
        "reopening v2 database must recreate missing tick index"
    );
    assert_eq!(reopened.load_events_since(100)?.len(), 3);
    Ok(())
}

#[test]
fn batch_entity_upsert_and_reopen_roundtrip_integrity() -> EngineResult<()> {
    let dir = TempDir::new()?;
    let db_path = dir.path().join("batch_roundtrip.sqlite");

    let chunk_a = ChunkCoord::new(0, 0);
    let chunk_b = ChunkCoord::new(1, -2);
    let chunk_c = ChunkCoord::new(-3, 4);

    let entity_ids: Vec<EntityUuid> = (0..120u64)
        .map(|i| EntityUuid::from_seed_and_index(9001, i))
        .collect();
    let payloads: Vec<Vec<u8>> = (0..120usize)
        .map(|i| format!(r#"{{"index":{i},"hp":{}}}"#, 100 + i).into_bytes())
        .collect();

    {
        let mut engine = SaveEngine::open_or_create(&db_path)?;

        // Empty batch returns 0 cleanly
        assert_eq!(engine.upsert_entities_batch(&[])?, 0);

        let batch: Vec<(EntityUuid, ChunkCoord, &[u8])> = entity_ids
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                let chunk = if i < 60 { chunk_a } else { chunk_b };
                (id, chunk, payloads[i].as_slice())
            })
            .collect();
        let written = engine.upsert_entities_batch(&batch)?;
        assert_eq!(written, 120);
        assert_eq!(engine.load_entities_in_chunk(chunk_a)?.len(), 60);
        assert_eq!(engine.load_entities_in_chunk(chunk_b)?.len(), 60);

        // Second batch moves first 10 entities from chunk_a to chunk_c with updated payloads
        let updated_payloads: Vec<Vec<u8>> = (0..10usize)
            .map(|i| format!(r#"{{"index":{i},"moved":true}}"#).into_bytes())
            .collect();
        let update_batch: Vec<(EntityUuid, ChunkCoord, &[u8])> = (0..10usize)
            .map(|i| (entity_ids[i], chunk_c, updated_payloads[i].as_slice()))
            .collect();
        assert_eq!(engine.upsert_entities_batch(&update_batch)?, 10);

        // Save world metadata, chunk delta, and events alongside batch entities
        let meta = WorldSaveMeta {
            save_format_version: CURRENT_SAVE_VERSION,
            world_id: WorldId::new(),
            world_seed: 77_8899,
            generator_version: 2,
            sim_tick: 420,
            sim_seconds: 7.0,
            rng_state_json: r#"{"seed":778899}"#.to_string(),
            sha256: String::new(),
        };
        engine.save_world_meta(&meta)?;
        engine.save_chunk_delta(chunk_c, true, b"chunk_c_delta_payload")?;
        let _ = engine.append_event(100, r#"{"kind":"early"}"#)?;
        let _ = engine.append_event(420, r#"{"kind":"latest"}"#)?;
        assert!(engine.verify_integrity()?);
    }

    // Reopen database from disk and verify full persistence round-trip
    let reopened = SaveEngine::open_or_create(&db_path)?;
    let meta = reopened
        .load_world_meta()?
        .ok_or_else(|| EngineError::not_found("Missing world meta after reopen"))?;
    assert_eq!(meta.world_seed, 77_8899);
    assert_eq!(meta.sim_tick, 420);

    assert_eq!(reopened.load_all_entities()?.len(), 120);
    assert_eq!(reopened.load_entities_in_chunk(chunk_a)?.len(), 50);
    assert_eq!(reopened.load_entities_in_chunk(chunk_b)?.len(), 60);

    let moved = reopened.load_entities_in_chunk(chunk_c)?;
    assert_eq!(moved.len(), 10);
    for (id, bytes) in moved {
        let idx = entity_ids
            .iter()
            .position(|&candidate| candidate == id)
            .ok_or_else(|| EngineError::not_found("Unexpected moved entity UUID"))?;
        assert!(idx < 10);
        assert_eq!(
            bytes,
            format!(r#"{{"index":{idx},"moved":true}}"#).into_bytes()
        );
    }

    assert_eq!(
        reopened.load_chunk_delta(chunk_c)?.as_deref(),
        Some(b"chunk_c_delta_payload".as_slice())
    );
    let recent_events = reopened.load_events_since(200)?;
    assert_eq!(recent_events.len(), 1);
    assert_eq!(recent_events[0].sim_tick, 420);
    assert!(reopened.verify_integrity()?);

    Ok(())
}

#[test]
fn snapshot_round_trip_preserves_all_tables_as_raw_blobs() -> EngineResult<()> {
    let dir = TempDir::new()?;
    let db_path = dir.path().join("snapshot_roundtrip.sqlite");
    let mut engine = SaveEngine::open_or_create(&db_path)?;

    let meta = WorldSaveMeta {
        save_format_version: CURRENT_SAVE_VERSION,
        world_id: WorldId::new(),
        world_seed: 9_876_543,
        generator_version: 1,
        sim_tick: 1_234,
        sim_seconds: 42.5,
        rng_state_json: r#"{"seed":9876543}"#.to_string(),
        sha256: String::new(),
    };
    engine.save_world_meta(&meta)?;

    let chunk = ChunkCoord::new(3, -2);
    let chunk_payload = b"repeat repeat repeat repeat repeat chunk payload";
    engine.save_chunk_delta(chunk, true, chunk_payload)?;

    let building = EntityUuid::new();
    let door = StructuralPartId::from_building_and_slot(building, 0, "gate");
    engine.upsert_structural_damage(building, door, 75.0, false, r#"{"open":false}"#)?;

    let entity = EntityUuid::new();
    engine.upsert_entity(entity, chunk, b"entity_alpha")?;

    let faction = FactionId::new();
    engine.upsert_faction(faction, b"faction_omega")?;

    engine.upsert_population("east_march", b"pop_x9")?;

    let _ev = engine.append_event(1_234, r#"{"kind":"snapshot_seed"}"#)?;

    let snap = engine.create_snapshot("full_world", 1_234)?;
    assert_eq!(snap.snapshot_id, "full_world");
    assert!(snap.compressed_bytes > 0);
    assert_eq!(engine.list_snapshots()?.len(), 1);

    // Mutate world state after the snapshot; restore must roll it back.
    engine.save_chunk_delta(chunk, true, b"mutated")?;
    engine.upsert_entity(entity, ChunkCoord::new(7, 7), b"entity_moved")?;
    engine.upsert_structural_damage(building, door, 0.0, true, r#"{"breached":true}"#)?;
    engine.upsert_faction(faction, b"faction_changed")?;

    engine.restore_snapshot("full_world")?;

    assert_eq!(
        engine.load_chunk_delta(chunk)?.as_deref(),
        Some(chunk_payload.as_slice())
    );
    let ents = engine.load_entities_in_chunk(chunk)?;
    assert_eq!(ents.len(), 1);
    assert_eq!(ents[0].1, b"entity_alpha");
    let parts = engine.load_structural_damage(building)?;
    assert_eq!(parts.len(), 1);
    assert!(!parts[0].destroyed);
    assert_eq!(parts[0].health, 75.0);
    assert_eq!(parts[0].state_json, r#"{"open":false}"#);
    assert_eq!(
        engine.load_faction(faction)?.as_deref(),
        Some(b"faction_omega".as_slice())
    );
    assert_eq!(
        engine.load_population("east_march")?.as_deref(),
        Some(b"pop_x9".as_slice())
    );
    let events = engine.load_events_since(0)?;
    assert!(
        events
            .iter()
            .any(|e| e.event_json == r#"{"kind":"snapshot_seed"}"#)
    );
    assert!(engine.verify_integrity()?);

    Ok(())
}

#[test]
fn snapshot_restores_legacy_json_bundle_for_backward_compat() -> EngineResult<()> {
    let dir = TempDir::new()?;
    let db_path = dir.path().join("legacy_snapshot.sqlite");
    let mut engine = SaveEngine::open_or_create(&db_path)?;

    // Seed current state that the legacy restore should replace.
    let chunk = ChunkCoord::new(0, 0);
    engine.save_chunk_delta(chunk, true, b"current_chunk")?;
    let entity = EntityUuid::new();
    engine.upsert_entity(entity, chunk, b"current_entity")?;
    let door = StructuralPartId::from_building_and_slot(entity, 0, "door");
    engine.upsert_structural_damage(entity, door, 50.0, false, r#"{"open":true}"#)?;
    let faction = FactionId::new();
    engine.upsert_faction(faction, b"current_faction")?;
    engine.upsert_population("zone", b"current_pop")?;
    let _ = engine.append_event(10, r#"{"tick":10}"#)?;

    let entity_str = entity.to_string();
    let faction_str = faction.to_string();

    // Legacy serde_json bundle: payload_zstd fields are JSON number arrays.
    let chunk_bytes = compress_zstd(b"legacy_chunk_payload")?;
    let chunk_array: serde_json::Value = chunk_bytes
        .iter()
        .map(|b| serde_json::Value::Number((*b).into()))
        .collect();
    let entity_bytes = compress_zstd(b"legacy_entity_payload")?;
    let entity_array: serde_json::Value = entity_bytes
        .iter()
        .map(|b| serde_json::Value::Number((*b).into()))
        .collect();
    let faction_bytes = compress_zstd(b"legacy_faction_payload")?;
    let faction_array: serde_json::Value = faction_bytes
        .iter()
        .map(|b| serde_json::Value::Number((*b).into()))
        .collect();
    let pop_bytes = compress_zstd(b"legacy_pop_payload")?;
    let pop_array: serde_json::Value = pop_bytes
        .iter()
        .map(|b| serde_json::Value::Number((*b).into()))
        .collect();

    let legacy_bundle = serde_json::json!({
        "save_meta": [["save_format_version","2"],["world_id","00000000-0000-0000-0000-000000000001"],["sim_tick","555"]],
        "chunk_deltas": [{"chunk_x":0,"chunk_z":0,"layer":0,"modified":1,"payload_zstd":chunk_array,"sha256":"cafebabe"}],
        "entities": [{"entity_uuid":entity_str,"chunk_x":0,"chunk_z":0,"payload_zstd":entity_array}],
        "structural_damage": [{"building_uuid":entity_str,"part_id":0,"health":100.0,"destroyed":0,"state_json":"{\"door\":true}"}],
        "factions": [[faction_str, faction_array]],
        "populations": [["zone", pop_array]],
        "event_log": [{"id":9,"sim_tick":555,"event_json":"{\"kind\":\"legacy\"}"}]
    });

    let compressed = compress_zstd(&serde_json::to_vec(&legacy_bundle)?)?;
    engine
        .database_mut()
        .connection()
        .execute(
            "INSERT INTO snapshots (snapshot_id, created_unix_secs, sim_tick, payload_zstd) VALUES (?1,?2,?3,?4)",
            params!["legacy_snap", 1000i64, 555i64, compressed],
        )
        .map_err(db_err)?;

    // Restore must understand the legacy JSON format (migration/compat path).
    engine.restore_snapshot("legacy_snap")?;

    assert_eq!(
        engine.load_chunk_delta(chunk)?.as_deref(),
        Some(b"legacy_chunk_payload".as_slice())
    );
    let ents = engine.load_entities_in_chunk(chunk)?;
    assert_eq!(ents.len(), 1);
    assert_eq!(ents[0].1, b"legacy_entity_payload");
    let parts = engine.load_structural_damage(entity)?;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].state_json, r#"{"door":true}"#);
    assert_eq!(
        engine.load_faction(faction)?.as_deref(),
        Some(b"legacy_faction_payload".as_slice())
    );
    assert_eq!(
        engine.load_population("zone")?.as_deref(),
        Some(b"legacy_pop_payload".as_slice())
    );
    let events = engine.load_events_since(0)?;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event_json, r#"{"kind":"legacy"}"#);

    Ok(())
}

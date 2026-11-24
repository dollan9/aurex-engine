#![forbid(unsafe_code)]

use aurex_core::{
    ChunkCoord, EngineError, EngineResult, EntityUuid, ErrorCode, FactionId, StructuralPartId,
    WorldId,
};
use aurex_persistence::database::{compress_zstd, db_err};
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

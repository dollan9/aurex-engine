#![forbid(unsafe_code)]

use crate::database::{db_err, decompress_zstd, sha256_hex};
use aurex_core::{EngineError, EngineResult, ErrorCode};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::collections::BTreeSet;

/// Current schema version managed by `SaveMigrator`.
pub const CURRENT_SAVE_VERSION: u32 = 2;

const V2_SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS save_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS chunk_deltas (
    chunk_x INTEGER NOT NULL,
    chunk_z INTEGER NOT NULL,
    layer INTEGER NOT NULL,
    modified INTEGER NOT NULL,
    payload_zstd BLOB NOT NULL,
    sha256 TEXT NOT NULL,
    PRIMARY KEY (chunk_x, chunk_z, layer)
);

CREATE TABLE IF NOT EXISTS entities (
    entity_uuid TEXT PRIMARY KEY,
    chunk_x INTEGER NOT NULL,
    chunk_z INTEGER NOT NULL,
    payload_zstd BLOB NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_entities_chunk ON entities (chunk_x, chunk_z);

CREATE TABLE IF NOT EXISTS structural_damage (
    building_uuid TEXT NOT NULL,
    part_id INTEGER NOT NULL,
    health REAL NOT NULL,
    destroyed INTEGER NOT NULL,
    state_json TEXT NOT NULL,
    PRIMARY KEY (building_uuid, part_id)
);

CREATE TABLE IF NOT EXISTS factions (
    faction_id TEXT PRIMARY KEY,
    payload_zstd BLOB NOT NULL
);

CREATE TABLE IF NOT EXISTS populations (
    region_key TEXT PRIMARY KEY,
    payload_zstd BLOB NOT NULL
);

CREATE TABLE IF NOT EXISTS event_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    sim_tick INTEGER NOT NULL,
    event_json TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_event_log_sim_tick ON event_log (sim_tick, id);

CREATE TABLE IF NOT EXISTS snapshots (
    snapshot_id TEXT PRIMARY KEY,
    created_unix_secs INTEGER NOT NULL,
    sim_tick INTEGER NOT NULL,
    payload_zstd BLOB NOT NULL
);
";

/// Transactional schema initializer and v1 -> v2 migrator for Aurex SQLite save databases.
pub struct SaveMigrator;

impl SaveMigrator {
    /// Initialize or migrate a save database to `CURRENT_SAVE_VERSION` inside a single transaction.
    pub fn migrate(conn: &mut Connection) -> EngineResult<u32> {
        let tx = conn.transaction().map_err(db_err)?;

        let has_save_meta: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'save_meta')",
                [],
                |row| row.get(0),
            )
            .map_err(db_err)?;

        if !has_save_meta {
            tx.execute_batch(V2_SCHEMA_SQL).map_err(db_err)?;
            set_format_version(&tx, CURRENT_SAVE_VERSION)?;
            tx.commit().map_err(db_err)?;
            return Ok(CURRENT_SAVE_VERSION);
        }

        let version_opt: Option<String> = tx
            .query_row(
                "SELECT value FROM save_meta WHERE key = 'save_format_version'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(db_err)?;

        let current_version: u32 = match version_opt {
            Some(v) => v.parse::<u32>().map_err(|e| {
                EngineError::new(
                    ErrorCode::ValidationFailed,
                    format!("Invalid save_format_version '{v}': {e}"),
                )
            })?,
            None => 1,
        };

        if current_version > CURRENT_SAVE_VERSION {
            return Err(EngineError::new(
                ErrorCode::UnsupportedOperation,
                format!(
                    "Save format version {current_version} is newer than supported version {CURRENT_SAVE_VERSION}"
                ),
            ));
        }

        if current_version == CURRENT_SAVE_VERSION {
            tx.execute_batch(V2_SCHEMA_SQL).map_err(db_err)?;
            tx.commit().map_err(db_err)?;
            return Ok(CURRENT_SAVE_VERSION);
        }

        if current_version != 1 {
            return Err(EngineError::new(
                ErrorCode::UnsupportedOperation,
                format!("Unsupported legacy save format version {current_version}"),
            ));
        }

        migrate_v1_to_v2(&tx)?;
        tx.commit().map_err(db_err)?;
        Ok(CURRENT_SAVE_VERSION)
    }
}

fn set_format_version(tx: &Transaction<'_>, version: u32) -> EngineResult<()> {
    tx.execute(
        "INSERT INTO save_meta (key, value) VALUES ('save_format_version', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![version.to_string()],
    )
    .map_err(db_err)?;
    Ok(())
}

fn migrate_v1_to_v2(tx: &Transaction<'_>) -> EngineResult<()> {
    let chunk_cols = table_columns(tx, "chunk_deltas")?;

    if !chunk_cols.is_empty() && !chunk_cols.contains("layer") {
        // Legacy v1 chunk_deltas lacked `layer` (and possibly `sha256`); rebuild cleanly.
        tx.execute_batch("ALTER TABLE chunk_deltas RENAME TO _v1_chunk_deltas;")
            .map_err(db_err)?;

        tx.execute_batch(V2_SCHEMA_SQL).map_err(db_err)?;

        let has_old_sha = chunk_cols.contains("sha256");
        let select_sql = if has_old_sha {
            "SELECT chunk_x, chunk_z, modified, payload_zstd, sha256 FROM _v1_chunk_deltas"
        } else {
            "SELECT chunk_x, chunk_z, modified, payload_zstd, '' FROM _v1_chunk_deltas"
        };

        let mut rows_to_insert: Vec<(i32, i32, i64, Vec<u8>, String)> = Vec::new();
        {
            let mut stmt = tx.prepare(select_sql).map_err(db_err)?;
            let mut rows = stmt.query([]).map_err(db_err)?;
            while let Some(row) = rows.next().map_err(db_err)? {
                let cx: i32 = row.get(0).map_err(db_err)?;
                let cz: i32 = row.get(1).map_err(db_err)?;
                let modified: i64 = row.get(2).map_err(db_err)?;
                let payload_zstd: Vec<u8> = row.get(3).map_err(db_err)?;
                let existing_sha: String = row.get(4).map_err(db_err)?;
                let final_sha = if existing_sha.is_empty() {
                    let decoded = decompress_zstd(&payload_zstd)?;
                    sha256_hex(&decoded)
                } else {
                    existing_sha
                };
                rows_to_insert.push((cx, cz, modified, payload_zstd, final_sha));
            }
        }

        for (cx, cz, modified, payload_zstd, sha) in rows_to_insert {
            tx.execute(
                "INSERT INTO chunk_deltas (chunk_x, chunk_z, layer, modified, payload_zstd, sha256)
                 VALUES (?1, ?2, 0, ?3, ?4, ?5)",
                params![cx, cz, modified, payload_zstd, sha],
            )
            .map_err(db_err)?;
        }

        tx.execute_batch("DROP TABLE _v1_chunk_deltas;")
            .map_err(db_err)?;
    } else {
        tx.execute_batch(V2_SCHEMA_SQL).map_err(db_err)?;
        let refreshed_cols = table_columns(tx, "chunk_deltas")?;
        if !refreshed_cols.contains("sha256") {
            tx.execute_batch(
                "ALTER TABLE chunk_deltas ADD COLUMN sha256 TEXT NOT NULL DEFAULT '';",
            )
            .map_err(db_err)?;
        }
        backfill_missing_chunk_sha256(tx)?;
    }

    set_format_version(tx, CURRENT_SAVE_VERSION)?;
    Ok(())
}

fn backfill_missing_chunk_sha256(tx: &Transaction<'_>) -> EngineResult<()> {
    let mut updates: Vec<(i32, i32, i32, String)> = Vec::new();
    {
        let mut stmt = tx
            .prepare(
                "SELECT chunk_x, chunk_z, layer, payload_zstd FROM chunk_deltas WHERE sha256 = ''",
            )
            .map_err(db_err)?;
        let mut rows = stmt.query([]).map_err(db_err)?;
        while let Some(row) = rows.next().map_err(db_err)? {
            let cx: i32 = row.get(0).map_err(db_err)?;
            let cz: i32 = row.get(1).map_err(db_err)?;
            let layer: i32 = row.get(2).map_err(db_err)?;
            let payload_zstd: Vec<u8> = row.get(3).map_err(db_err)?;
            let decoded = decompress_zstd(&payload_zstd)?;
            let sha = sha256_hex(&decoded);
            updates.push((cx, cz, layer, sha));
        }
    }

    for (cx, cz, layer, sha) in updates {
        tx.execute(
            "UPDATE chunk_deltas SET sha256 = ?1 WHERE chunk_x = ?2 AND chunk_z = ?3 AND layer = ?4",
            params![sha, cx, cz, layer],
        )
        .map_err(db_err)?;
    }

    Ok(())
}

fn table_columns(tx: &Transaction<'_>, table: &str) -> EngineResult<BTreeSet<String>> {
    let mut cols = BTreeSet::new();
    let pragma = format!("PRAGMA table_info({table})");
    let mut stmt = tx.prepare(&pragma).map_err(db_err)?;
    let mut rows = stmt.query([]).map_err(db_err)?;
    while let Some(row) = rows.next().map_err(db_err)? {
        let name: String = row.get(1).map_err(db_err)?;
        cols.insert(name);
    }
    Ok(cols)
}

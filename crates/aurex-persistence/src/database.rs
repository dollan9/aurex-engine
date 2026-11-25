#![forbid(unsafe_code)]

use aurex_core::{EngineError, EngineResult, ErrorCode};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const ZSTD_COMPRESSION_LEVEL: i32 = 3;

/// Default SQLite busy wait timeout in milliseconds before returning `SQLITE_BUSY`.
pub const DEFAULT_BUSY_TIMEOUT_MS: i64 = 5_000;
/// Default SQLite page cache size in KiB (negative value = KiB; `-32768` = 32 MiB).
pub const DEFAULT_CACHE_SIZE_KIB: i64 = -32_768;
/// Default SQLite memory-mapped read window in bytes (128 MiB).
pub const DEFAULT_MMAP_SIZE_BYTES: i64 = 134_217_728;
/// Default SQLite WAL auto-checkpoint threshold in pages.
pub const DEFAULT_WAL_AUTOCHECKPOINT_PAGES: i64 = 2_000;

#[must_use]
pub fn db_err(err: rusqlite::Error) -> EngineError {
    EngineError::new(ErrorCode::DatabaseFailure, format!("SQLite error: {err}"))
}

#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn compress_zstd(data: &[u8]) -> EngineResult<Vec<u8>> {
    zstd::stream::encode_all(data, ZSTD_COMPRESSION_LEVEL).map_err(|e| {
        EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Zstd compression failed: {e}"),
        )
    })
}

pub fn decompress_zstd(compressed: &[u8]) -> EngineResult<Vec<u8>> {
    zstd::stream::decode_all(compressed).map_err(|e| {
        EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Zstd decompression failed: {e}"),
        )
    })
}

/// Low-level SQLite connection wrapper configured with WAL journaling and foreign keys.
#[derive(Debug)]
pub struct SaveDatabase {
    conn: Connection,
}

impl SaveDatabase {
    /// Open or create a SQLite save database at `path` with WAL mode and foreign keys enabled.
    pub fn open_or_create(path: &Path) -> EngineResult<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path).map_err(db_err)?;
        configure_pragmas(&conn)?;
        Ok(Self { conn })
    }

    /// Open an ephemeral in-memory SQLite save database.
    pub fn open_in_memory() -> EngineResult<Self> {
        let conn = Connection::open_in_memory().map_err(db_err)?;
        configure_pragmas(&conn)?;
        Ok(Self { conn })
    }

    #[must_use]
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn connection_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

fn configure_pragmas(conn: &Connection) -> EngineResult<()> {
    let sql = format!(
        "PRAGMA busy_timeout = {DEFAULT_BUSY_TIMEOUT_MS};
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = {DEFAULT_CACHE_SIZE_KIB};
         PRAGMA mmap_size = {DEFAULT_MMAP_SIZE_BYTES};
         PRAGMA wal_autocheckpoint = {DEFAULT_WAL_AUTOCHECKPOINT_PAGES};"
    );
    conn.execute_batch(&sql).map_err(db_err)
}

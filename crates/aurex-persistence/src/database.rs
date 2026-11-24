#![forbid(unsafe_code)]

use aurex_core::{EngineError, EngineResult, ErrorCode};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const ZSTD_COMPRESSION_LEVEL: i32 = 3;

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
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
        .map_err(db_err)
}

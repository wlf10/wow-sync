//! Local upload history, backed by SQLite.
//!
//! Why a database and not a JSON file: the history is data, not a handful of
//! settings. It grows with every upload, it is queried by sha256 on every
//! start (the `/api/sv` channel allows 10 uploads per hour, so re-sending a
//! known file wastes the budget), and it must survive a crash mid-write.
//!
//! Settings deliberately stay in `settings.json`: five values that people edit
//! by hand and carry between machines.
//!
//! The old `state.json` is migrated on first open and renamed to
//! `state.json.bak`, so nothing is lost and the old file stays inspectable.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// How many uploads we keep. The database could hold everything, but the window
/// shows the tail and the dedupe check only needs recent rows.
pub const KEEP_RECORDS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UploadRecord {
    pub sha256: String,
    pub file: String,
    pub bytes: u64,
    /// unix time of the upload (seconds)
    pub uploaded_at: u64,
    /// "done" | "failed" | "duplicate"
    pub status: String,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub new_players: i64,
    #[serde(default)]
    pub updated: i64,
    #[serde(default)]
    pub skipped: i64,
    #[serde(default)]
    pub error: Option<String>,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens the history database, creating it and importing the legacy JSON.
    ///
    /// An unusable database (corruption, no permission) is not fatal: the app
    /// must still start and upload, so we fall back to an in-memory store and
    /// lose only the dedupe history.
    pub fn open(path: &Path) -> Store {
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                let _ = fs::create_dir_all(dir);
            }
        }
        match Connection::open(path) {
            Ok(conn) => {
                let store = Store { conn };
                if let Err(e) = store.prepare(path) {
                    eprintln!("history: cannot prepare {}: {e}", path.display());
                    return Store::memory();
                }
                store
            }
            Err(e) => {
                eprintln!("history: cannot open {}: {e}", path.display());
                Store::memory()
            }
        }
    }

    /// Fallback store with the same API that persists nothing.
    fn memory() -> Store {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        let store = Store { conn };
        let _ = store.create_schema();
        store
    }

    fn prepare(&self, path: &Path) -> rusqlite::Result<()> {
        self.create_schema()?;
        self.migrate_legacy_json(path);
        Ok(())
    }

    fn create_schema(&self) -> rusqlite::Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS uploads (
                 sha256      TEXT PRIMARY KEY,
                 file        TEXT    NOT NULL,
                 bytes       INTEGER NOT NULL,
                 uploaded_at INTEGER NOT NULL,
                 status      TEXT    NOT NULL,
                 total       INTEGER NOT NULL DEFAULT 0,
                 new_players INTEGER NOT NULL DEFAULT 0,
                 updated     INTEGER NOT NULL DEFAULT 0,
                 skipped     INTEGER NOT NULL DEFAULT 0,
                 error       TEXT
             );
             CREATE INDEX IF NOT EXISTS uploads_uploaded_at
                 ON uploads (uploaded_at DESC);",
        )
    }

    /// One-time import of the previous `state.json`. The file is renamed, not
    /// deleted: if the import ever goes wrong the records are still there.
    fn migrate_legacy_json(&self, db_path: &Path) {
        let legacy = db_path.with_file_name("state.json");
        if !legacy.exists() {
            return;
        }
        let Ok(text) = fs::read_to_string(&legacy) else {
            return;
        };
        let Ok(old) = serde_json::from_str::<LegacyStore>(&text) else {
            return;
        };
        let backup = legacy.with_extension("json.bak");
        if !old.uploads.is_empty() {
            for rec in old.uploads {
                let _ = self.insert(&rec);
            }
            eprintln!(
                "history: imported {} record(s) from state.json",
                self.len()
            );
        }
        let _ = fs::rename(&legacy, backup);
    }

    /// Was a successful upload of this sha256 already recorded?
    pub fn known(&self, sha: &str) -> Option<UploadRecord> {
        self.conn
            .query_row(
                "SELECT sha256, file, bytes, uploaded_at, status, total, new_players,
                        updated, skipped, error
                   FROM uploads WHERE sha256 = ?1 AND status = 'done'",
                params![sha],
                row_to_record,
            )
            .optional()
            .ok()
            .flatten()
    }

    /// Inserts or replaces the record with the same sha256 and trims the tail.
    pub fn push(&mut self, rec: UploadRecord) -> Result<(), String> {
        self.insert(&rec).map_err(|e| e.to_string())?;
        self.trim().map_err(|e| e.to_string())
    }

    fn insert(&self, rec: &UploadRecord) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO uploads (sha256, file, bytes, uploaded_at, status, total,
                                  new_players, updated, skipped, error)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(sha256) DO UPDATE SET
                 file        = excluded.file,
                 bytes       = excluded.bytes,
                 uploaded_at = excluded.uploaded_at,
                 status      = excluded.status,
                 total       = excluded.total,
                 new_players = excluded.new_players,
                 updated     = excluded.updated,
                 skipped     = excluded.skipped,
                 error       = excluded.error",
            params![
                rec.sha256,
                rec.file,
                rec.bytes as i64,
                rec.uploaded_at as i64,
                rec.status,
                rec.total,
                rec.new_players,
                rec.updated,
                rec.skipped,
                rec.error,
            ],
        )?;
        Ok(())
    }

    fn trim(&self) -> rusqlite::Result<()> {
        self.conn.execute(
            "DELETE FROM uploads WHERE sha256 NOT IN (
                 SELECT sha256 FROM uploads ORDER BY uploaded_at DESC LIMIT ?1
             )",
            params![KEEP_RECORDS as i64],
        )?;
        Ok(())
    }

    /// Newest first — the order both the window and the CLI print.
    pub fn recent(&self, limit: usize) -> Vec<UploadRecord> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT sha256, file, bytes, uploaded_at, status, total, new_players,
                    updated, skipped, error
               FROM uploads ORDER BY uploaded_at DESC LIMIT ?1",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map(params![limit as i64], row_to_record) else {
            return Vec::new();
        };
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn len(&self) -> usize {
        self.conn
            .query_row("SELECT count(*) FROM uploads", [], |row| {
                row.get::<_, i64>(0)
            })
            .map(|n| n as usize)
            .unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn row_to_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<UploadRecord> {
    Ok(UploadRecord {
        sha256: row.get(0)?,
        file: row.get(1)?,
        bytes: row.get::<_, i64>(2)? as u64,
        uploaded_at: row.get::<_, i64>(3)? as u64,
        status: row.get(4)?,
        total: row.get(5)?,
        new_players: row.get(6)?,
        updated: row.get(7)?,
        skipped: row.get(8)?,
        error: row.get(9)?,
    })
}

/// Shape of the pre-SQLite `state.json`.
#[derive(Deserialize)]
struct LegacyStore {
    #[serde(default)]
    uploads: Vec<UploadRecord>,
}

/// Path to the history database: the OS data directory (Linux ~/.local/share,
/// macOS ~/Library/Application Support, Windows %APPDATA%).
pub fn default_path() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("wowrealmpulse").join("history.db")
}

/// Path from the environment or the default. `WOWREALMPULSE_STATE` names the
/// state file, and its directory is reused for the database, so existing setups
/// and tests keep working unchanged.
pub fn path_from_env() -> PathBuf {
    match std::env::var_os("WOWREALMPULSE_STATE") {
        Some(p) => PathBuf::from(p).with_file_name("history.db"),
        None => default_path(),
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

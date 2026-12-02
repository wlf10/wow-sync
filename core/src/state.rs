//! Local memory of the files already sent.
//!
//! Why: /api/sv allows 10 uploads per hour per IP and deduplicates by sha256.
//! Without local memory the app would push the same file again on every restart,
//! get a 409 and waste the hourly budget for nothing.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// How many records we keep. The SV file grows, but 200 records is months.
pub const KEEP_RECORDS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub uploads: Vec<UploadRecord>,
}

impl Store {
    /// Reads the history. A corrupt or missing file is not an error: we start
    /// with an empty history, otherwise a damaged state.json blocks startup
    /// forever.
    pub fn load(path: &Path) -> Store {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Store::default(),
        }
    }

    /// Atomic write: a temporary file first, then rename. A crash in the middle
    /// never leaves a half-written JSON behind.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                fs::create_dir_all(dir)?;
            }
        }
        let data = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &data)?;
        fs::rename(&tmp, path)
    }

    /// Was a successful upload of this sha256 already recorded?
    pub fn known(&self, sha: &str) -> Option<&UploadRecord> {
        self.uploads
            .iter()
            .find(|r| r.sha256 == sha && r.status == "done")
    }

    /// Newest records first, a duplicate sha replaces the old entry and the tail
    /// is trimmed.
    pub fn push(&mut self, rec: UploadRecord) {
        self.uploads.retain(|r| r.sha256 != rec.sha256);
        self.uploads.insert(0, rec);
        self.uploads.truncate(KEEP_RECORDS);
    }
}

/// Path to state.json: the OS data directory (Linux ~/.local/share, macOS
/// ~/Library/Application Support, Windows %APPDATA%).
pub fn default_path() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("wowrealmpulse").join("state.json")
}

/// Path from the environment or the default one. WOWREALMPULSE_STATE is needed
/// by tests and for running several profiles on one machine.
pub fn path_from_env() -> PathBuf {
    match std::env::var_os("WOWREALMPULSE_STATE") {
        Some(p) => PathBuf::from(p),
        None => default_path(),
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

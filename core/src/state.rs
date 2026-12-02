//! Локальная память об отправленных файлах.
//!
//! Зачем: у /api/sv лимит 10 заливок в час с одного IP и дедуп по sha256.
//! Без локальной памяти приложение на каждой перезагрузке заново гнало бы
//! тот же файл, получало 409 и жгло часовой бюджет впустую.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Сколько записей храним. Файл SV растёт, но 200 записей — это месяцы.
pub const KEEP_RECORDS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadRecord {
    pub sha256: String,
    pub file: String,
    pub bytes: u64,
    /// unix-время отправки (секунды)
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
    /// Читает историю. Битый или отсутствующий файл — не ошибка: начинаем с
    /// пустой истории, иначе повреждённый state.json навсегда блокирует запуск.
    pub fn load(path: &Path) -> Store {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Store::default(),
        }
    }

    /// Атомарная запись: сначала временный файл, потом rename. Обрыв на
    /// середине не оставит полу-записанный JSON.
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

    /// Успешная отправка этого sha256 уже была?
    pub fn known(&self, sha: &str) -> Option<&UploadRecord> {
        self.uploads
            .iter()
            .find(|r| r.sha256 == sha && r.status == "done")
    }

    /// Новые записи сверху, дубликат по sha заменяется, хвост обрезается.
    pub fn push(&mut self, rec: UploadRecord) {
        self.uploads.retain(|r| r.sha256 != rec.sha256);
        self.uploads.insert(0, rec);
        self.uploads.truncate(KEEP_RECORDS);
    }
}

/// Путь к state.json: каталог данных ОС (Linux ~/.local/share, macOS
/// ~/Library/Application Support, Windows %APPDATA%).
pub fn default_path() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("wowrealmpulse").join("state.json")
}

/// Путь из окружения или по умолчанию. WOWREALMPULSE_STATE нужен тестам и для
/// нескольких профилей на одной машине.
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

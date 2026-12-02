//! Настройки оболочки: сайт, автослежение, интервал, ключ боевого канала.
//!
//! Лежат рядом с state.json (`…/wowsync/settings.json`), а не в реестре и не
//! в конфиге Tauri: путь считается ядром через WOWSYNC_STATE, поэтому GUI и
//! CLI видят один и тот же набор данных и тесты могут подменить каталог.
//!
//! Ключ `rp_…` пока только хранится: файловый канал боевой статистики
//! (`docs/combat-file-channel.md`) ещё не готов, и притворяться, что он
//! работает, хуже, чем явно показать поле «будет позже».

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use wowsync_core::state;
use wowsync_core::upload::DEFAULT_SITE;

/// Ниже 30 с опрос бессмыслен: SV пишется только на логауте/reload.
pub const MIN_INTERVAL: u64 = 30;
/// Верхняя граница — сутки: больше похоже на «выключено», для этого есть флаг.
pub const MAX_INTERVAL: u64 = 86_400;

#[derive(Debug, Clone, Serialize, Deserialize)]
// serde(default) на уровне структуры: старый settings.json без новых полей
// должен читаться, а не ронять окно при первом запуске после обновления.
#[serde(default)]
pub struct Settings {
    pub site: String,
    pub auto_upload: bool,
    pub interval_secs: u64,
    pub api_key: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            site: DEFAULT_SITE.to_string(),
            auto_upload: true,
            interval_secs: 300,
            api_key: String::new(),
        }
    }
}

/// Путь к настройкам — в каталоге состояния, с тем же переопределением
/// через окружение, что и у истории.
pub fn path() -> PathBuf {
    state::path_from_env().with_file_name("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = match fs::read_to_string(path()) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Settings::default(),
        };
        // Битое значение из прошлой версии не должно блокировать запуск.
        let _ = s.normalize();
        s
    }

    /// Приводит значения к допустимым. Ошибка — только если сайт не URL:
    /// остальное чинится молча, потому что пользователь тут ни при чём.
    pub fn normalize(&mut self) -> Result<(), String> {
        self.site = self.site.trim().trim_end_matches('/').to_string();
        if self.site.is_empty() {
            self.site = DEFAULT_SITE.to_string();
        }
        if !(self.site.starts_with("http://") || self.site.starts_with("https://")) {
            return Err(format!("адрес сайта должен начинаться с https:// (сейчас «{}»)", self.site));
        }
        self.interval_secs = self.interval_secs.clamp(MIN_INTERVAL, MAX_INTERVAL);
        self.api_key = self.api_key.trim().to_string();
        Ok(())
    }

    /// Атомарная запись — как в Store::save: обрыв не оставит половину JSON.
    pub fn save(&self) -> Result<(), String> {
        let p = path();
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("не удалось создать {}: {e}", dir.display()))?;
        }
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = p.with_extension("json.tmp");
        fs::write(&tmp, &data).map_err(|e| format!("не удалось записать настройки: {e}"))?;
        fs::rename(&tmp, &p).map_err(|e| format!("не удалось сохранить настройки: {e}"))
    }
}

//! Shell settings: site, auto-watch, interval, combat channel key.
//!
//! They live next to state.json (`…/wowrealmpulse/settings.json`), not in the
//! registry and not in the Tauri config: the path is computed by the core through
//! WOWREALMPULSE_STATE, so the GUI and the CLI see the same set of data and
//! tests can substitute the directory.
//!
//! The `rp_…` key is used by the combat channel: the file RealmPulse.lua goes to
//! `/api/combat/sv` with this key (see `upload_combat` in lib.rs).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use wowrealmpulse_core::state;
use wowrealmpulse_core::upload::DEFAULT_SITE;

/// Below 30 s polling is pointless: the SV is written only on logout/reload.
pub const MIN_INTERVAL: u64 = 30;
/// The upper bound is a day: more looks like "disabled", and there is a flag for that.
pub const MAX_INTERVAL: u64 = 86_400;

#[derive(Debug, Clone, Serialize, Deserialize)]
// serde(default) at struct level: an old settings.json without the new fields
// must be readable instead of breaking the window on the first launch after an
// update.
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

/// Path to the settings — inside the state directory, with the same environment
/// override as the history.
pub fn path() -> PathBuf {
    state::path_from_env().with_file_name("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = match fs::read_to_string(path()) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Settings::default(),
        };
        // A broken value from a previous version must not block startup.
        let _ = s.normalize();
        s
    }

    /// Brings the values into the allowed range. It only fails when the site is
    /// not a URL: everything else is fixed silently, because the user is not to
    /// blame for it.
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

    /// Atomic write — as in Store::save: an interruption leaves no half JSON.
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// WOWREALMPULSE_STATE is a process-wide variable, so the tests that touch
    /// it run one at a time: otherwise they overwrite each other's directory.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn normalize_keeps_default_site_and_clamps_interval() {
        let mut s = Settings::default();
        s.site = "  https://foragerstats.com/  ".into();
        s.interval_secs = 5;
        s.normalize().unwrap();
        assert_eq!(s.site, "https://foragerstats.com");
        assert_eq!(s.interval_secs, MIN_INTERVAL);

        s.interval_secs = 10 * MAX_INTERVAL;
        s.normalize().unwrap();
        assert_eq!(s.interval_secs, MAX_INTERVAL);
    }

    #[test]
    fn normalize_rejects_address_without_scheme() {
        let mut s = Settings::default();
        s.site = "foragerstats.com".into();
        assert!(s.normalize().is_err());
    }

    #[test]
    fn empty_site_falls_back_to_default() {
        let mut s = Settings::default();
        s.site = "   ".into();
        s.normalize().unwrap();
        assert_eq!(s.site, DEFAULT_SITE);
    }

    #[test]
    fn save_load_roundtrip_next_to_state() {
        let _guard = ENV_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("wowrealmpulse-settings-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("WOWREALMPULSE_STATE", dir.join("state.json"));

        let mut s = Settings::default();
        s.site = "https://example.test".into();
        s.auto_upload = false;
        s.interval_secs = 600;
        s.api_key = " rp_test ".into();
        s.normalize().unwrap();
        s.save().unwrap();

        let back = Settings::load();
        assert_eq!(back.site, "https://example.test");
        assert!(!back.auto_upload);
        assert_eq!(back.interval_secs, 600);
        assert_eq!(back.api_key, "rp_test");
        assert!(path().ends_with("settings.json"));

        std::env::remove_var("WOWREALMPULSE_STATE");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! Auto-watch: poll mtime and upload a changed NearbySpy.
//!
//! The game writes SavedVariables only on logout and `/reload`, so there is no
//! point watching the content: if mtime changed, the file changed. Comparing by
//! mtime instead of sha saves reading 3–15 MB on every tick; the exact "already
//! uploaded" check is done by the core by sha before sending.
//!
//! There is one thread and it lives as long as the app: it reads the settings on
//! every tick, so the interval changes without restarting the watcher.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wowrealmpulse_core::discovery;

use crate::{run_upload, AppState};

#[derive(Serialize, Clone)]
struct Tick {
    at: u64,
    /// The file the watcher is currently interested in (the last NearbySpy found).
    path: Option<String>,
    modified: Option<u64>,
    /// What was decided on this tick: idle | sent | failed | busy.
    action: String,
    message: Option<String>,
}

pub fn age_ru(unix: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if unix == 0 || unix > now {
        return "—".to_string();
    }
    let d = now - unix;
    if d < 60 {
        format!("{d} с назад")
    } else if d < 3600 {
        format!("{} мин назад", d / 60)
    } else if d < 86_400 {
        format!("{} ч назад", d / 3600)
    } else {
        format!("{} дн назад", d / 86_400)
    }
}

fn newest_nearbyspy(roots: &[PathBuf]) -> Option<wowrealmpulse_core::discovery::SvFile> {
    discovery::discover_in(roots)
        .into_iter()
        .filter_map(|c| c.nearbyspy)
        .max_by_key(|f| f.modified)
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        // What we have already seen: path + mtime. None means "not looked yet",
        // and then the first tick treats the file as new and checks it by sha
        // (cheap if it is already in the history).
        let mut seen: Option<(PathBuf, u64)> = None;

        loop {
            if app.state::<AppState>().stop.load(Ordering::Relaxed) {
                break;
            }
            let settings = app.state::<AppState>().settings();

            if settings.auto_upload {
                // Folders from Settings are re-read every tick, so adding a
                // game path takes effect without restarting the app.
                let roots = discovery::roots_with(&settings.game_roots);
                let file = newest_nearbyspy(&roots);
                let fresh = match (&file, &seen) {
                    (Some(f), Some((p, m))) => p != &f.path || *m != f.modified,
                    (Some(_), None) => true,
                    (None, _) => false,
                };
                if let Some(f) = file {
                    let mut action = "idle".to_string();
                    let mut message = None;
                    if fresh {
                        let path = f.path.clone();
                        seen = Some((path.clone(), f.modified));
                        match tauri::async_runtime::block_on(run_upload(&app, path, None, false)) {
                            Ok(r) => {
                                action = "sent".into();
                                message = Some(r.note.unwrap_or_else(|| {
                                    format!("{} записей", r.total)
                                }));
                            }
                            Err(e) => {
                                // Being busy is not an error: a manual upload
                                // simply got ahead of the watcher and the next
                                // tick will retry.
                                action = if e.contains("уже идёт") { "busy" } else { "failed" }.into();
                                message = Some(e);
                            }
                        }
                    }
                    let _ = app.emit(
                        "watch://tick",
                        Tick {
                            at: wowrealmpulse_core::state::now_unix(),
                            path: Some(f.path.to_string_lossy().to_string()),
                            modified: Some(f.modified),
                            action,
                            message,
                        },
                    );
                } else {
                    let _ = app.emit(
                        "watch://tick",
                        Tick {
                            at: wowrealmpulse_core::state::now_unix(),
                            path: None,
                            modified: None,
                            action: "idle".into(),
                            message: Some("клиенты WoW не найдены".into()),
                        },
                    );
                }
            }

            // Sleep in short steps: a settings change and quitting must not wait
            // for the whole interval (up to 24 hours).
            let deadline = std::time::Instant::now() + Duration::from_secs(settings.interval_secs);
            while std::time::Instant::now() < deadline {
                if app.state::<AppState>().stop.load(Ordering::Relaxed) {
                    return;
                }
                thread::sleep(Duration::from_millis(500));
            }
        }
    });
}

//! Автослежение: опрос mtime и выгрузка изменившегося NearbySpy.
//!
//! Игра пишет SavedVariables только на логауте и `/reload`, поэтому следить
//! за содержимым незачем: меняется mtime — менялся и файл. Сравнение по
//! mtime, а не по sha, экономит чтение 3–15 МБ на каждом тике; точную
//! проверку «уже загружено» делает ядро по sha перед отправкой.
//!
//! Поток один и живёт столько же, сколько приложение: настройки он читает
//! на каждом тике, поэтому интервал меняется без перезапуска слежения.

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
    /// Файл, который сейчас интересует слежение (последний найденный NearbySpy).
    path: Option<String>,
    modified: Option<u64>,
    /// Что решили на этом тике: idle | sent | failed | busy.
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

fn newest_nearbyspy() -> Option<wowrealmpulse_core::discovery::SvFile> {
    discovery::discover()
        .into_iter()
        .filter_map(|c| c.nearbyspy)
        .max_by_key(|f| f.modified)
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        // Что уже видели: путь + mtime. None — «ещё не смотрели», тогда
        // первый же тик считает файл новым и проверяет его по sha (дёшево,
        // если он уже в истории).
        let mut seen: Option<(PathBuf, u64)> = None;

        loop {
            if app.state::<AppState>().stop.load(Ordering::Relaxed) {
                break;
            }
            let settings = app.state::<AppState>().settings();

            if settings.auto_upload {
                let file = newest_nearbyspy();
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
                                // Занятость — не ошибка: ручная отправка просто
                                // опередила слежение, и следующий тик всё повторит.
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

            // Спим короткими шагами: смена настроек и выход не должны ждать
            // полный интервал (до 24 часов).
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

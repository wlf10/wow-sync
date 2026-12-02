//! Application window: commands for the Svelte front end, tray and auto-watch.
//!
//! The core (client discovery, upload, history) lives in `wowrealmpulse-core`
//! and the `wowrealmpulse` CLI uses the very same code. This file is only the
//! shell: turning results into JSON for the window, progress events and the
//! Tauri lifecycle.
//!
//! Why events instead of returning a value from a command: uploading a large
//! file takes tens of seconds (the server parses the SV in a queue) and the
//! window must see that something is happening. The command still returns the
//! final result — the front end needs both the outcome and the intermediate
//! stages.

mod settings;
mod watcher;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use wowrealmpulse_core::discovery::{self, Client, SvFile};
use wowrealmpulse_core::state::{self, Store, UploadRecord};
use wowrealmpulse_core::upload::{sha256_hex, Outcome, Uploader, MAX_BYTES, POLL_TIMEOUT};

use settings::Settings;

/// Name of the main window. A single source of truth: both the tray and
/// single-instance look it up.
const MAIN_WINDOW: &str = "main";

/// Shell state. `busy` exists because /api/sv allows 10 uploads per hour: two
/// concurrent uploads (button + auto-watch) would waste the budget and get in
/// each other's way, and the progress in the window would become meaningless.
struct AppState {
    settings: Mutex<Settings>,
    busy: AtomicBool,
    /// Tell the background watcher "we are leaving": the thread must not outlive
    /// the window.
    stop: AtomicBool,
    /// Is the tray up? This decides whether the close button hides the window:
    /// without a tray (Linux without appindicator) closing must quit the app,
    /// otherwise the window disappears with no way back.
    tray: AtomicBool,
}

impl AppState {
    fn new(settings: Settings) -> AppState {
        AppState {
            settings: Mutex::new(settings),
            busy: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            tray: AtomicBool::new(false),
        }
    }

    fn settings(&self) -> Settings {
        self.settings.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// "One upload at a time" guard. Returns None when another one is already running.
struct BusyGuard<'a>(&'a AtomicBool);

impl<'a> BusyGuard<'a> {
    fn acquire(flag: &'a AtomicBool) -> Option<BusyGuard<'a>> {
        flag.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| BusyGuard(flag))
    }
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Serialize)]
struct ScanReport {
    clients: Vec<Client>,
    /// The freshest NearbySpy — what the "Upload" button picks by default.
    newest_nearbyspy: Option<SvFile>,
    /// How many clients actually have files (clients without an SV are not listed).
    scanned_at: u64,
}

#[derive(Serialize, Clone)]
struct Progress {
    /// read | hash | skipped | post | waiting | done | error
    stage: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    elapsed_secs: Option<u64>,
}

#[derive(Serialize, Clone)]
struct UploadResult {
    /// done | failed | duplicate | skipped
    status: String,
    file: String,
    bytes: u64,
    sha256: String,
    total: i64,
    new_players: i64,
    updated: i64,
    skipped: i64,
    uploaded_at: u64,
    error: Option<String>,
    /// Human-readable reason for "skipped"/"duplicate", shown by the window.
    note: Option<String>,
}

impl UploadResult {
    fn from_record(rec: &UploadRecord, note: Option<String>) -> UploadResult {
        UploadResult {
            status: rec.status.clone(),
            file: rec.file.clone(),
            bytes: rec.bytes,
            sha256: rec.sha256.clone(),
            total: rec.total,
            new_players: rec.new_players,
            updated: rec.updated,
            skipped: rec.skipped,
            uploaded_at: rec.uploaded_at,
            error: rec.error.clone(),
            note,
        }
    }
}

fn emit(app: &AppHandle, stage: &str, message: impl Into<String>, elapsed: Option<u64>) {
    let _ = app.emit(
        "upload://progress",
        Progress {
            stage: stage.to_string(),
            message: message.into(),
            elapsed_secs: elapsed,
        },
    );
}

fn make_record(sha: &str, path: &std::path::Path, bytes: u64, status: &str) -> UploadRecord {
    UploadRecord {
        sha256: sha.to_string(),
        file: path.to_string_lossy().to_string(),
        bytes,
        uploaded_at: state::now_unix(),
        status: status.to_string(),
        total: 0,
        new_players: 0,
        updated: 0,
        skipped: 0,
        error: None,
    }
}

fn save_store(store: &Store) -> Result<(), String> {
    store
        .save(&state::path_from_env())
        .map_err(|e| format!("не удалось сохранить историю: {e}"))
}

/// Full upload pass. The same function for the button, the tray and the
/// watcher: otherwise three copies of the "when not to upload" rules would
/// drift apart.
async fn run_upload(
    app: &AppHandle,
    path: PathBuf,
    site: Option<String>,
    force: bool,
) -> Result<UploadResult, String> {
    let st = app.state::<AppState>();
    let _busy = BusyGuard::acquire(&st.busy)
        .ok_or("уже идёт отправка — дождитесь её окончания")?;

    let settings = st.settings();
    let site = site
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(settings.site);

    emit(app, "read", format!("читаю {}", path.display()), None);
    let p = path.clone();
    let (raw, sha) = tauri::async_runtime::spawn_blocking(move || -> Result<(Vec<u8>, String), String> {
        let raw = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        // The sha is computed before the upload: the local history uses it to
        // decide that the file has already been sent (10/hour limit).
        let sha = sha256_hex(&raw);
        Ok((raw, sha))
    })
    .await
    .map_err(|e| e.to_string())??;

    if raw.len() as u64 > MAX_BYTES {
        let msg = format!("файл больше {} МБ — сервер такой не примет", MAX_BYTES >> 20);
        emit(app, "error", msg.clone(), None);
        return Err(msg);
    }
    let bytes = raw.len() as u64;
    emit(
        app,
        "hash",
        format!("sha256 {}…, {:.1} МБ", &sha[..12.min(sha.len())], mb(bytes)),
        None,
    );

    let store_path = state::path_from_env();
    let mut store = Store::load(&store_path);
    if !force {
        if let Some(prev) = store.known(&sha) {
            let msg = format!(
                "этот файл уже загружен {} — лимит не тратим",
                watcher::age_ru(prev.uploaded_at)
            );
            emit(app, "skipped", msg.clone(), None);
            let mut res = UploadResult::from_record(prev, Some(msg));
            res.status = "skipped".into();
            return Ok(res);
        }
    }

    emit(app, "post", format!("отправляю на {site}"), None);
    // The ticker exists because the server parses the SV in a queue and on 3 MB
    // that takes tens of seconds: without a live counter the window looks hung.
    // It sleeps in small steps so the join after the upload does not hold the
    // thread for an extra second.
    let ticker_stop = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let ticker = {
        let app = app.clone();
        let stop = Arc::clone(&ticker_stop);
        thread::spawn(move || {
            let mut ticks: u64 = 0;
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(100));
                ticks += 1;
                if ticks % 10 == 0 && !stop.load(Ordering::Relaxed) {
                    emit(
                        &app,
                        "waiting",
                        "сервер разбирает файл…",
                        Some(started.elapsed().as_secs()),
                    );
                }
            }
        })
    };

    let fname = path.to_string_lossy().to_string();
    let site_for_net = site.clone();
    // The sha is needed after the upload too (for the history record), so the
    // thread gets a copy.
    let sha_for_net = sha.clone();
    // Networking goes to the blocking pool: ureq is synchronous and must not
    // hold a runtime thread, otherwise the window stops answering commands.
    let net = tauri::async_runtime::spawn_blocking(move || {
        Uploader::new(&site_for_net).upload_bytes(&fname, &raw, &sha_for_net, POLL_TIMEOUT)
    })
    .await
    .map_err(|e| e.to_string())?;

    ticker_stop.store(true, Ordering::Relaxed);
    let _ = ticker.join();
    let elapsed = started.elapsed().as_secs();

    match net {
        Ok(Outcome::Done(rec)) => {
            let note = match rec.status.as_str() {
                "done" => format!(
                    "готово за {elapsed} с: всего {}, новых {}, обновлено {}, пропущено {}",
                    rec.total, rec.new_players, rec.updated, rec.skipped
                ),
                "failed" => rec
                    .error
                    .clone()
                    .unwrap_or_else(|| "сервер не смог разобрать файл".into()),
                _ => format!("статус сервера: {}", rec.status),
            };
            let result = UploadResult::from_record(&rec, Some(note.clone()));
            store.push(rec);
            save_store(&store)?;
            emit(app, "done", note, Some(elapsed));
            Ok(result)
        }
        Ok(Outcome::Duplicate(_)) => {
            let mut rec = make_record(&sha, &path, bytes, "duplicate");
            rec.error = Some("сервер уже принимал этот файл".into());
            let note =
                "сервер уже принимал этот файл (sha256 совпал) — лимит не потрачен".to_string();
            let result = UploadResult::from_record(&rec, Some(note.clone()));
            store.push(rec);
            save_store(&store)?;
            emit(app, "done", note, Some(elapsed));
            Ok(result)
        }
        Err(e) => {
            let msg = e.to_string();
            let mut rec = make_record(&sha, &path, bytes, "failed");
            rec.error = Some(msg.clone());
            store.push(rec);
            let _ = save_store(&store);
            emit(app, "error", msg.clone(), Some(elapsed));
            Err(msg)
        }
    }
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// Folders to scan: what the user picked in Settings first, then the platform
/// defaults. Every discovery path in the app goes through this, so a folder
/// added in the window is used by the buttons, the tray and auto-watch alike.
fn discovery_roots(settings: &Settings) -> Vec<PathBuf> {
    discovery::roots_with(&settings.game_roots)
}

/// Upload of the freshest NearbySpy. Needed by the tray, by the "Upload now"
/// button and by auto-watch — all three paths go through one function.
async fn upload_newest(app: &AppHandle) -> Result<UploadResult, String> {
    let roots = discovery_roots(&app.state::<AppState>().settings());
    let file = tauri::async_runtime::spawn_blocking(move || {
        discovery::discover_in(&roots)
            .into_iter()
            .filter_map(|c| c.nearbyspy)
            .max_by_key(|f| f.modified)
    })
    .await
    .map_err(|e| e.to_string())?
    .ok_or("NearbySpy.lua не найден — запустите игру хотя бы раз")?;
    run_upload(app, file.path, None, false).await
}

#[tauri::command]
async fn scan_clients(app: AppHandle) -> Result<ScanReport, String> {
    let roots = discovery_roots(&app.state::<AppState>().settings());
    tauri::async_runtime::spawn_blocking(move || {
        let clients = discovery::discover_in(&roots);
        let newest_nearbyspy = clients
            .iter()
            .filter_map(|c| c.nearbyspy.as_ref())
            .max_by_key(|f| f.modified)
            .cloned();
        ScanReport {
            clients,
            newest_nearbyspy,
            scanned_at: state::now_unix(),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn upload(
    app: AppHandle,
    path: String,
    site: Option<String>,
    force: Option<bool>,
) -> Result<UploadResult, String> {
    run_upload(&app, PathBuf::from(path), site, force.unwrap_or(false)).await
}

/// "Upload now" from the window: no path needed, the freshest NearbySpy is used.
#[tauri::command]
async fn upload_newest_cmd(app: AppHandle) -> Result<UploadResult, String> {
    upload_newest(&app).await
}

#[tauri::command]
async fn history() -> Result<Vec<UploadRecord>, String> {
    tauri::async_runtime::spawn_blocking(|| Store::load(&state::path_from_env()).uploads)
        .await
        .map_err(|e| e.to_string())
}

/// Server statistics for the Stats tab. The site caches the aggregates for a
/// minute, so refreshing on demand costs nothing; the time zone decides how
/// the prime-time grid is bucketed.
#[tauri::command]
async fn stats(app: AppHandle, tz: Option<String>) -> Result<wowrealmpulse_core::stats::Stats, String> {
    let site = app.state::<AppState>().settings().site;
    let tz = tz.unwrap_or_else(|| "UTC".to_string());
    tauri::async_runtime::spawn_blocking(move || wowrealmpulse_core::stats::fetch(&site, &tz))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Result of a combat upload for the window: the counters come from the server
/// response instead of being computed on the client — RealmPulse.lua is parsed
/// by the site.
#[derive(Serialize)]
struct CombatResult {
    file: String,
    bytes: u64,
    runs: i64,
    runs_new: i64,
    runs_skipped: i64,
    encounters: i64,
    entries: i64,
    spells: i64,
    empty_runs: i64,
    invalid_runs: i64,
    truncated: bool,
}

/// Upload of RealmPulse fights: the file goes to /api/combat/sv with the key rp_…
///
/// The key is mandatory (fights belong to an account), so it is checked BEFORE
/// the network: "get the key in your profile" is more useful than a 401 after
/// uploading megabytes. The path is optional — without it the freshest
/// RealmPulse found is used.
#[tauri::command]
async fn upload_combat(
    app: AppHandle,
    path: Option<String>,
    site: Option<String>,
) -> Result<CombatResult, String> {
    let st = app.state::<AppState>();
    let _busy = BusyGuard::acquire(&st.busy)
        .ok_or("уже идёт отправка — дождитесь её окончания")?;

    let settings = st.settings();
    let key = settings.api_key.trim().to_string();
    if !key.starts_with("rp_") {
        let msg = "бои выгружаются по персональному ключу rp_…: сайт → профиль → API-ключи";
        emit(&app, "error", msg, None);
        return Err(msg.to_string());
    }
    // Roots are taken before `settings.site` is moved into `site` below.
    let roots = discovery_roots(&settings);
    let site = site
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(settings.site);

    let path = match path.map(PathBuf::from) {
        Some(p) => p,
        None => {
            tauri::async_runtime::spawn_blocking(move || {
                discovery::discover_in(&roots)
                    .into_iter()
                    .filter_map(|c| c.realmpulse)
                    .max_by_key(|f| f.modified)
            })
            .await
            .map_err(|e| e.to_string())?
            .ok_or("RealmPulse.lua не найден — аддон RealmPulse ещё ничего не записал")?
            .path
        }
    };

    let name = path.to_string_lossy().to_string();
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    emit(&app, "read", format!("читаю {name}"), None);

    let started = Instant::now();
    let p = path.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        Uploader::new(&site).upload_combat_file(&p, &key)
    })
    .await
    .map_err(|e| e.to_string())?;

    let elapsed = started.elapsed().as_secs();
    let summary = match outcome {
        Ok(s) => s,
        Err(e) => {
            let msg = e.to_string();
            emit(&app, "error", msg.clone(), Some(elapsed));
            return Err(msg);
        }
    };

    emit(
        &app,
        "done",
        format!(
            "бои: заходов {} (новых {}, уже было {}), энкаунтеров {}, способностей {}",
            summary.runs, summary.runs_new, summary.runs_skipped, summary.encounters, summary.spells
        ),
        Some(elapsed),
    );

    Ok(CombatResult {
        file: name,
        bytes,
        runs: summary.runs,
        runs_new: summary.runs_new,
        runs_skipped: summary.runs_skipped,
        encounters: summary.encounters,
        entries: summary.entries,
        spells: summary.spells,
        empty_runs: summary.empty_runs,
        invalid_runs: summary.invalid_runs,
        truncated: summary.truncated,
    })
}

#[tauri::command]
fn settings_load(app: AppHandle) -> Settings {
    app.state::<AppState>().settings()
}

#[tauri::command]
fn settings_save(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    let mut s = settings;
    s.normalize()?;
    s.save()?;
    let st = app.state::<AppState>();
    if let Ok(mut cur) = st.settings.lock() {
        *cur = s.clone();
    }
    let _ = app.emit("settings://changed", s.clone());
    Ok(s)
}

/// Where the state is written — shown in the settings so the user can find the
/// history and settings.json by hand.
#[tauri::command]
fn paths() -> Paths {
    Paths {
        state: state::path_from_env().to_string_lossy().to_string(),
        settings: settings::path().to_string_lossy().to_string(),
        site_default: wowrealmpulse_core::upload::DEFAULT_SITE.to_string(),
    }
}

#[derive(Serialize)]
struct Paths {
    state: String,
    settings: String,
    site_default: String,
}

/// Is there a file not uploaded yet: the window shows this on the button.
#[derive(Serialize)]
struct StatusHint {
    pending: bool,
    modified: Option<u64>,
    path: Option<String>,
}

#[tauri::command]
async fn pending_upload(app: AppHandle) -> Result<StatusHint, String> {
    let roots = discovery_roots(&app.state::<AppState>().settings());
    tauri::async_runtime::spawn_blocking(move || {
        let newest = discovery::discover_in(&roots)
            .into_iter()
            .filter_map(|c| c.nearbyspy)
            .max_by_key(|f| f.modified);
        let Some(f) = newest else {
            return StatusHint {
                pending: false,
                modified: None,
                path: None,
            };
        };
        let store = Store::load(&state::path_from_env());
        // The exact comparison is by sha, but to avoid reading 3 MB on every
        // look at the window we first compare mtime against the last upload.
        let last_uploaded = store.uploads.first().map(|r| r.uploaded_at).unwrap_or(0);
        StatusHint {
            pending: f.modified > last_uploaded,
            modified: Some(f.modified),
            path: Some(f.path.to_string_lossy().to_string()),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN_WINDOW) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    use tauri_plugin_notification::NotificationExt;
    // A notification is a nice bonus: if the OS denied the permission we stay
    // silent, the result is still visible in the window and in the history.
    let _ = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .show();
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Открыть", true, None::<&str>)?;
    let upload = MenuItem::with_id(app, "upload", "Выгрузить сейчас", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &upload, &quit])?;

    let mut builder = TrayIconBuilder::with_id("WowrealmpulseTray")
        .menu(&menu)
        .tooltip("RealmPulse — выгрузка SavedVariables")
        // The left button opens the window, the menu is on the right: otherwise
        // on Windows the usual "click the icon = open" does not work.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "upload" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    match upload_newest(&app).await {
                        Ok(r) => notify(
                            &app,
                            "RealmPulse: выгрузка завершена",
                            &format!(
                                "{} записей, новых {}",
                                r.total, r.new_players
                            ),
                        ),
                        Err(e) => notify(&app, "RealmPulse: выгрузка не удалась", &e),
                    }
                });
            }
            "quit" => {
                app.state::<AppState>().stop.store(true, Ordering::SeqCst);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.state::<AppState>().tray.store(true, Ordering::SeqCst);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::new(Settings::load());

    tauri::Builder::default()
        // single-instance must be the first plugin: it decides whether this
        // process lives at all, before everything else is initialised.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_notification::init())
        // Folder picker for "where the game is installed" in Settings.
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            // No argument needed: the app already starts into the tray when
            // auto-watch is enabled.
            None,
        ))
        .manage(state)
        .setup(|app| {
            let handle = app.handle().clone();
            // The tray may fail to come up (Linux without appindicator) — not a
            // reason to skip starting: the window works either way.
            let _ = build_tray(&handle);
            watcher::spawn(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let tray = app
                    .state::<AppState>()
                    .tray
                    .load(Ordering::SeqCst);
                if window.label() == MAIN_WINDOW && tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            scan_clients,
            upload,
            upload_newest_cmd,
            upload_combat,
            stats,
            history,
            pending_upload,
            paths,
            settings_load,
            settings_save,
        ])
        .run(tauri::generate_context!())
        .expect("не удалось запустить приложение");
}

//! wowrealmpulse — console front end over wowrealmpulse-core.
//!
//! Same logic as the GUI will have: find a client, upload the SV, remember the
//! sha. The CLI is not a formality: uploads are tested with it before the window
//! exists, and it stays for scripts and cron.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use wowrealmpulse_core::discovery::{self, Client};
use wowrealmpulse_core::state::{self, Store, UploadRecord};
use wowrealmpulse_core::upload::{Outcome, Uploader, DEFAULT_SITE};

const HELP: &str = "\
wowrealmpulse — выгрузка SavedVariables NearbySpy на foragerstats.com

  wowrealmpulse scan [--json]          найти клиенты WoW и их SavedVariables
  wowrealmpulse upload [--file PATH] [--site URL] [--force]
                                 отправить один файл (по умолчанию самый свежий)
  wowrealmpulse auto   [--site URL] [--force]
                                 отправить свежие SV всех найденных клиентов
  wowrealmpulse watch  [--interval SEC] [--site URL]
                                 то же в цикле (по умолчанию 300 с)
  wowrealmpulse history                показать локальную историю отправок
  wowrealmpulse combat [--file PATH] [--key rp_…] [--site URL]
                                 отправить RealmPulse.lua на /api/combat/sv

  --site URL   адрес сайта (по умолчанию https://foragerstats.com)
  --force      отправить даже если такой sha256 уже отправлялся
  --key        ключ rp_… для боёв (иначе RP_API_KEY из окружения)

Состояние: WOWREALMPULSE_STATE (по умолчанию каталог данных ОС).
Поиск:     WOWREALMPULSE_ROOTS (дополнительные корни через ':').
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().cloned().unwrap_or_else(|| "scan".to_string());
    if matches!(cmd.as_str(), "-h" | "--help" | "help") {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }

    let mut opts = Opts::default();
    if let Err(e) = opts.parse(&args[1..]) {
        eprintln!("{e}\n\n{HELP}");
        return ExitCode::from(2);
    }

    let result = match cmd.as_str() {
        "scan" => cmd_scan(opts.json),
        "upload" => cmd_upload(&opts),
        "auto" => cmd_auto(&opts),
        "watch" => cmd_watch(&opts),
        "history" => cmd_history(),
        "combat" => cmd_combat(&opts),
        other => {
            eprintln!("неизвестная команда: {other}\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ошибка: {e}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Default)]
struct Opts {
    site: Option<String>,
    file: Option<PathBuf>,
    key: Option<String>,
    force: bool,
    json: bool,
    interval: Option<u64>,
}

impl Opts {
    fn parse(&mut self, args: &[String]) -> Result<(), String> {
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--site" => {
                    i += 1;
                    self.site = Some(
                        args.get(i)
                            .ok_or("--site требует значение")?
                            .trim_end_matches('/')
                            .to_string(),
                    );
                }
                "--file" => {
                    i += 1;
                    self.file = Some(PathBuf::from(args.get(i).ok_or("--file требует путь")?));
                }
                "--key" => {
                    i += 1;
                    self.key = Some(args.get(i).ok_or("--key требует значение rp_…")?.clone());
                }
                "--interval" => {
                    i += 1;
                    let raw = args.get(i).ok_or("--interval требует секунды")?;
                    self.interval = Some(raw.parse().map_err(|_| "--interval: нужно число секунд")?);
                }
                "--force" => self.force = true,
                "--json" => self.json = true,
                other => return Err(format!("неизвестный аргумент: {other}")),
            }
            i += 1;
        }
        Ok(())
    }

    fn site(&self) -> &str {
        self.site.as_deref().unwrap_or(DEFAULT_SITE)
    }
}

fn cmd_scan(json: bool) -> Result<(), String> {
    let clients = discovery::discover();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&clients).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    if clients.is_empty() {
        println!("клиенты WoW не найдены.");
        println!("подсказка: укажите каталог игры через WOWREALMPULSE_ROOTS=/путь");
        return Ok(());
    }
    for c in &clients {
        println!(
            "{}  [{}]  аккаунт {}",
            c.root.display(),
            c.flavor,
            c.account
        );
        for f in [c.nearbyspy.as_ref(), c.realmpulse.as_ref()].into_iter().flatten() {
            println!(
                "    {:<12} {:>10}  {}  ({})",
                f.kind,
                human_bytes(f.size),
                age(f.modified),
                f.path.display()
            );
        }
    }
    if let Some(newest) = discovery::newest_overall(&clients) {
        println!("\nсамый свежий: {} ({})", newest.path.display(), age(newest.modified));
    }
    Ok(())
}

fn cmd_upload(opts: &Opts) -> Result<(), String> {
    let path = match &opts.file {
        Some(p) => p.clone(),
        None => {
            let clients = discovery::discover();
            // Default is the freshest NearbySpy: the combat channel still lives
            // on the server (see M1b), RealmPulse has its own story.
            let newest = clients
                .iter()
                .filter_map(|c| c.nearbyspy.as_ref())
                .max_by_key(|f| f.modified)
                .ok_or("нечего отправлять: NearbySpy.lua не найден")?;
            newest.path.clone()
        }
    };
    let mut store = Store::load(&state::path_from_env());
    send_one(&path, opts.site(), opts.force, &mut store).map(|_| ())
}

fn cmd_auto(opts: &Opts) -> Result<(), String> {
    let clients = discovery::discover();
    if clients.is_empty() {
        return Err("клиенты WoW не найдены".into());
    }
    let mut store = Store::load(&state::path_from_env());
    let mut sent = 0usize;
    let mut skipped = 0usize;
    for c in &clients {
        let Some(f) = c.nearbyspy.as_ref() else {
            continue;
        };
        match send_one(&f.path, opts.site(), opts.force, &mut store) {
            Ok(true) => sent += 1,
            Ok(false) => skipped += 1,
            Err(e) => eprintln!("{}: {e}", f.path.display()),
        }
    }
    println!("\nитого: отправлено {sent}, пропущено {skipped}");
    Ok(())
}

fn cmd_watch(opts: &Opts) -> Result<(), String> {
    let every = opts.interval.unwrap_or(300).max(15);
    println!("слежение: опрос каждые {every} с, Ctrl+C для выхода");
    loop {
        match cmd_auto(opts) {
            Ok(()) => {}
            Err(e) => eprintln!("{e}"),
        }
        std::thread::sleep(Duration::from_secs(every));
    }
}

/// Upload of RealmPulse fights: the path is optional (defaults to the freshest
/// file), the key comes from `--key`, otherwise from RP_API_KEY (same name as
/// the old upload_combat.py) or WOWREALMPULSE_COMBAT_KEY.
fn cmd_combat(opts: &Opts) -> Result<(), String> {
    let path = match &opts.file {
        Some(p) => p.clone(),
        None => {
            let clients = discovery::discover();
            clients
                .iter()
                .filter_map(|c| c.realmpulse.as_ref())
                .max_by_key(|f| f.modified)
                .ok_or("RealmPulse.lua не найден — аддон RealmPulse ещё ничего не записал")?
                .path
                .clone()
        }
    };
    let key = opts
        .key
        .clone()
        .or_else(|| std::env::var("RP_API_KEY").ok())
        .or_else(|| std::env::var("WOWREALMPULSE_COMBAT_KEY").ok())
        .unwrap_or_default();
    if !key.trim().starts_with("rp_") {
        return Err(
            "нужен ключ rp_…: --key, RP_API_KEY или WOWREALMPULSE_COMBAT_KEY (сайт → профиль → API-ключи)"
                .into(),
        );
    }

    println!("{}: отправляю бои на {}/api/combat/sv", path.display(), opts.site());
    let started = std::time::Instant::now();
    let summary = Uploader::new(opts.site())
        .upload_combat_file(&path, &key)
        .map_err(|e| e.to_string())?;
    println!(
        "  заходов {} (новых {}, уже было {}) · энкаунтеров {} · записей метра {} · способностей {} · {:.1} с",
        summary.runs,
        summary.runs_new,
        summary.runs_skipped,
        summary.encounters,
        summary.entries,
        summary.spells,
        started.elapsed().as_secs_f64()
    );
    if summary.empty_runs > 0 {
        println!("  заходов без боёв (не сохраняются сайтом): {}", summary.empty_runs);
    }
    if summary.invalid_runs > 0 {
        println!("  заходов без времени старта (отброшены): {}", summary.invalid_runs);
    }
    if summary.truncated {
        println!("  в файле больше заходов, чем сервер берёт за раз — взяты последние");
    }
    Ok(())
}

fn cmd_history() -> Result<(), String> {
    let path = state::path_from_env();
    let store = Store::load(&path);
    println!("история: {}", path.display());
    if store.uploads.is_empty() {
        println!("пока пусто");
        return Ok(());
    }
    for r in &store.uploads {
        println!(
            "{}  {:<9} {:>9}  total {:<6} new {:<5} upd {:<5} skip {:<5} {}",
            age(r.uploaded_at),
            r.status,
            human_bytes(r.bytes),
            r.total,
            r.new_players,
            r.updated,
            r.skipped,
            r.error.as_deref().unwrap_or("")
        );
    }
    Ok(())
}

/// true — the file went to the server (or the server said "already there"),
/// false — skipped.
fn send_one(
    path: &std::path::Path,
    site: &str,
    force: bool,
    store: &mut Store,
) -> Result<bool, String> {
    let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let sha = wowrealmpulse_core::upload::sha256_hex(&raw);
    if !force {
        if let Some(prev) = store.known(&sha) {
            println!(
                "{}: без изменений с {} — не отправляю",
                path.display(),
                age(prev.uploaded_at)
            );
            return Ok(false);
        }
    }

    println!(
        "{}: отправляю {} на {}",
        path.display(),
        human_bytes(raw.len() as u64),
        site
    );
    let uploader = Uploader::new(site);
    match uploader.upload_bytes(&path.to_string_lossy(), &raw, &sha, Duration::from_secs(120)) {
        Ok(Outcome::Duplicate(_)) => {
            let mut rec = record(&sha, path, raw.len() as u64, "duplicate");
            rec.error = Some("сервер уже принимал этот файл".into());
            store.push(rec);
            save(store)?;
            println!("  уже было на сервере (sha256 совпал) — лимит не потрачен");
            Ok(true)
        }
        Ok(Outcome::Done(rec)) => {
            println!(
                "  {}: всего {} / новых {} / обновлено {} / пропущено {}",
                rec.status, rec.total, rec.new_players, rec.updated, rec.skipped
            );
            if let Some(e) = &rec.error {
                println!("  ошибка сервера: {e}");
            }
            store.push(rec);
            save(store)?;
            Ok(true)
        }
        Err(e) => {
            let mut rec = record(&sha, path, raw.len() as u64, "failed");
            rec.error = Some(e.to_string());
            store.push(rec);
            let _ = save(store);
            Err(e.to_string())
        }
    }
}

fn record(sha: &str, path: &std::path::Path, bytes: u64, status: &str) -> UploadRecord {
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

fn save(store: &Store) -> Result<(), String> {
    store
        .save(&state::path_from_env())
        .map_err(|e| format!("не удалось сохранить историю: {e}"))
}

fn human_bytes(n: u64) -> String {
    const KB: f64 = 1024.0;
    let n = n as f64;
    if n < KB {
        format!("{n:.0} Б")
    } else if n < KB * KB {
        format!("{:.1} КБ", n / KB)
    } else {
        format!("{:.1} МБ", n / (KB * KB))
    }
}

fn age(unix: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if unix == 0 || unix > now {
        return "—".into();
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

// Client is imported to keep future subcommand signatures readable.
#[allow(dead_code)]
fn _assert_client(_: &Client) {}

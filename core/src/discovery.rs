//! Поиск установленных клиентов WoW и файлов SavedVariables.
//!
//! Клиент ставится куда угодно: на macOS часто на внешний диск (/Volumes/…),
//! на Windows — на любой из дисков, на Linux — внутрь Wine/Proton-префикса
//! Steam или Lutris. Поэтому «угадать путь» нельзя: перебираем известные
//! места, а найденное проверяем по структуре каталогов, а не по имени игры.
//!
//! Структура, по которой узнаём клиент:
//!   <install>/<flavour>/WTF/Account/<ACCOUNT>/SavedVariables/<Name>.lua
//! Признак флейвора — наличие подкаталога WTF, а не имя `_retail_`.

use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Имена файлов, которые нас интересуют, и короткий ключ для UI.
pub const SV_NAMES: [(&str, &str); 2] = [
    ("NearbySpy.lua", "nearbyspy"),
    ("RealmPulse.lua", "realmpulse"),
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SvFile {
    /// "nearbyspy" | "realmpulse"
    pub kind: String,
    pub path: PathBuf,
    pub size: u64,
    /// unix-время последней записи (секунды), 0 если не удалось прочитать
    pub modified: u64,
    pub flavor: String,
    pub account: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Client {
    /// Каталог установки (там, где лежат _retail_/_forever_/…)
    pub root: PathBuf,
    pub flavor: String,
    pub account: String,
    pub sv_dir: PathBuf,
    pub nearbyspy: Option<SvFile>,
    pub realmpulse: Option<SvFile>,
}

impl Client {
    /// Самая свежая запись среди найденных файлов.
    pub fn newest(&self) -> Option<&SvFile> {
        [self.nearbyspy.as_ref(), self.realmpulse.as_ref()]
            .into_iter()
            .flatten()
            .max_by_key(|f| f.modified)
    }
}

/// Корни, которые имеет смысл смотреть на этой ОС. Отсутствие каталога —
/// норма, а не ошибка: список всегда шире реальности.
pub fn default_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();

    // Явный список через переменную окружения: разделитель ':' на unix,
    // ';' на Windows (там двоеточие — часть пути).
    if let Some(raw) = std::env::var_os("WOWREALMPULSE_ROOTS") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        for part in raw.to_string_lossy().split(sep) {
            if !part.trim().is_empty() {
                roots.push(PathBuf::from(part.trim()));
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        roots.push(PathBuf::from("/Applications/World of Warcraft"));
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("Applications/World of Warcraft"));
            roots.push(home.join("Games/World of Warcraft"));
        }
        // Внешние диски: /Volumes/<disk>/World of Warcraft и .../games/World of Warcraft
        if let Ok(entries) = fs::read_dir("/Volumes") {
            for entry in entries.flatten() {
                let vol = entry.path();
                roots.push(vol.join("World of Warcraft"));
                roots.push(vol.join("games/World of Warcraft"));
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Some(base) = std::env::var_os(var) {
                roots.push(PathBuf::from(base).join("World of Warcraft"));
            }
        }
        for letter in b'C'..=b'Z' {
            let drive = format!("{}:\\", letter as char);
            roots.push(PathBuf::from(&drive).join("World of Warcraft"));
            roots.push(PathBuf::from(&drive).join("Games\\World of Warcraft"));
            roots.push(PathBuf::from(&drive).join("Games"));
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("Games/World of Warcraft"));
            roots.push(
                home.join(".wine/drive_c/Program Files (x86)/World of Warcraft"),
            );
            roots.push(home.join(".wine/drive_c/World of Warcraft"));
            // Steam и Lutris держат игру в префиксе: .../compatdata/<appid>/pfx/drive_c/…
            let steam_bases = [
                home.join(".steam/steam"),
                home.join(".local/share/Steam"),
                home.join(".var/app/com.valvesoftware.Steam/data/Steam"),
            ];
            for base in steam_bases {
                let compat = base.join("steamapps/compatdata");
                if let Ok(entries) = fs::read_dir(&compat) {
                    for entry in entries.flatten() {
                        let drive_c = entry.path().join("pfx/drive_c");
                        roots.push(drive_c.join("Program Files (x86)/World of Warcraft"));
                        roots.push(drive_c.join("Program Files/World of Warcraft"));
                    }
                }
            }
            let lutris = home.join("Games");
            if let Ok(entries) = fs::read_dir(&lutris) {
                for entry in entries.flatten() {
                    let drive_c = entry.path().join("drive_c");
                    roots.push(drive_c.join("Program Files (x86)/World of Warcraft"));
                }
            }
        }
    }

    roots
}

/// Поиск по стандартным местам текущей ОС.
pub fn discover() -> Vec<Client> {
    discover_in(&default_roots())
}

/// Поиск по заданным корням. Отдельная функция — чтобы тесты работали на
/// синтетическом дереве каталогов, не завися от установленной игры.
pub fn discover_in(roots: &[PathBuf]) -> Vec<Client> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut out: Vec<Client> = Vec::new();
    for root in roots {
        for client in scan_root(root) {
            let key = fs::canonicalize(&client.sv_dir).unwrap_or_else(|_| client.sv_dir.clone());
            if seen.insert(key) {
                out.push(client);
            }
        }
    }
    out.sort_by(|a, b| {
        let am = a.newest().map(|f| f.modified).unwrap_or(0);
        let bm = b.newest().map(|f| f.modified).unwrap_or(0);
        bm.cmp(&am)
    });
    out
}

/// Корень может быть как каталогом установки (внутри несколько флейворов),
/// так и самим флейвором (`…/_forever_`). Понимаем оба случая.
pub fn scan_root(root: &Path) -> Vec<Client> {
    let mut out = Vec::new();
    if is_flavor_dir(root) {
        out.extend(scan_flavor(root, root));
        return out;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && is_flavor_dir(&path) {
            out.extend(scan_flavor(&path, root));
        }
    }
    out
}

/// Флейвор узнаём по наличию WTF — имя каталога (`_retail_`, `_forever_`,
/// `_classic_era_`, `_ptr_`) может быть любым и меняется между версиями.
fn is_flavor_dir(path: &Path) -> bool {
    path.join("WTF").is_dir()
}

fn scan_flavor(flavor_dir: &Path, root: &Path) -> Vec<Client> {
    let flavor = flavor_dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut out = Vec::new();
    let accounts = flavor_dir.join("WTF").join("Account");
    let Ok(entries) = fs::read_dir(&accounts) else {
        return out;
    };
    for entry in entries.flatten() {
        let account_dir = entry.path();
        if !account_dir.is_dir() {
            continue;
        }
        let sv_dir = account_dir.join("SavedVariables");
        if !sv_dir.is_dir() {
            continue;
        }
        let account = account_dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut client = Client {
            root: root.to_path_buf(),
            flavor: flavor.clone(),
            account,
            sv_dir: sv_dir.clone(),
            nearbyspy: None,
            realmpulse: None,
        };
        for (name, kind) in SV_NAMES {
            let path = sv_dir.join(name);
            if let Some(file) = read_sv(&path, kind, &flavor, &client.account) {
                match kind {
                    "nearbyspy" => client.nearbyspy = Some(file),
                    "realmpulse" => client.realmpulse = Some(file),
                    _ => {}
                }
            }
        }
        if client.nearbyspy.is_some() || client.realmpulse.is_some() {
            out.push(client);
        }
    }
    out
}

fn read_sv(path: &Path, kind: &str, flavor: &str, account: &str) -> Option<SvFile> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some(SvFile {
        kind: kind.to_string(),
        path: path.to_path_buf(),
        size: meta.len(),
        modified,
        flavor: flavor.to_string(),
        account: account.to_string(),
    })
}

/// Самый свежий файл во всём наборе — то, что предлагаем отправить первым.
pub fn newest_overall(clients: &[Client]) -> Option<SvFile> {
    clients
        .iter()
        .filter_map(|c| c.newest().cloned())
        .max_by_key(|f| f.modified)
}

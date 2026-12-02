//! Finding installed WoW clients and their SavedVariables files.
//!
//! The game can live anywhere: on macOS it is often on an external disk
//! (/Volumes/…), on Windows on any of the drives, on Linux inside a Wine/Proton
//! prefix managed by Steam or Lutris. So guessing a path is not an option: we
//! walk known locations and verify each candidate by its directory structure,
//! not by the name of the game.
//!
//! The structure that identifies a client:
//!   <install>/<flavour>/WTF/Account/<ACCOUNT>/SavedVariables/<Name>.lua
//! A flavour is recognised by the presence of a WTF subdirectory, not by the
//! name `_retail_`.

use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// File names we care about, with a short key for the UI.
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
    /// unix mtime in seconds, 0 when the timestamp could not be read
    pub modified: u64,
    pub flavor: String,
    pub account: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Client {
    /// Install directory (the one holding _retail_/_forever_/…)
    pub root: PathBuf,
    pub flavor: String,
    pub account: String,
    pub sv_dir: PathBuf,
    pub nearbyspy: Option<SvFile>,
    pub realmpulse: Option<SvFile>,
}

impl Client {
    /// The freshest of the files found for this client.
    pub fn newest(&self) -> Option<&SvFile> {
        [self.nearbyspy.as_ref(), self.realmpulse.as_ref()]
            .into_iter()
            .flatten()
            .max_by_key(|f| f.modified)
    }
}

/// Roots worth looking at on this OS. A missing directory is normal, not an
/// error: the list is always wider than reality.
pub fn default_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();

    // Explicit list from an environment variable: ':' as separator on unix,
    // ';' on Windows (where a colon is part of the path).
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
        // External disks: /Volumes/<disk>/World of Warcraft and .../games/World of Warcraft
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
            // Steam and Lutris keep the game inside a prefix: .../compatdata/<appid>/pfx/drive_c/…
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

/// Roots for a settings-aware scan: the folders the user picked go first, then
/// the platform defaults. Extra roots deliberately come first so a manually
/// chosen install wins over a stale copy somewhere in a default location.
pub fn roots_with(extra: &[String]) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = extra
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    roots.extend(default_roots());
    roots
}

/// Discovery that also honours the folders configured in the app settings.
pub fn discover_with(extra: &[String]) -> Vec<Client> {
    discover_in(&roots_with(extra))
}

/// Search the standard locations of the current OS.
pub fn discover() -> Vec<Client> {
    discover_in(&default_roots())
}

/// Search the given roots. A separate function so tests can run on a synthetic
/// directory tree instead of depending on an installed game.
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

/// A root can be either an install directory (containing several flavours) or
/// a flavour itself (`…/_forever_`). Both cases are handled.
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

/// A flavour is recognised by the presence of WTF: the directory name
/// (`_retail_`, `_forever_`, `_classic_era_`, `_ptr_`) can be anything and
/// changes between game versions.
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

/// The freshest file across the whole set — the one we offer to send first.
pub fn newest_overall(clients: &[Client]) -> Option<SvFile> {
    clients
        .iter()
        .filter_map(|c| c.newest().cloned())
        .max_by_key(|f| f.modified)
}

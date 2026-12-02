# wowrealmpulse — upload SavedVariables to foragerstats.com

A cross-platform application (macOS / Windows / Linux) that finds an installed
World of Warcraft client, reads `NearbySpy.lua` from
`WTF/Account/<account>/SavedVariables/` and sends it to the site.

## Key decision: the client parses nothing

The server parses SavedVariables (`POST /api/sv`, the `sv_jobs` queue in Go).
The client sends the bytes, gets `202` with an `upload_id` + `sha256` and polls
`/api/sv/status` until `done | failed`. Therefore:

- there is no Lua parser in the client, so there is no second source of truth
  about the v3 record layout (it lives in the addon, in `site/sv.go` and in
  `scripts/parse_nearbyspy.py`; a fourth copy would be just another thing to
  keep in sync);
- fixing the format on the server does not require updating installed clients;
- the installer stays small and the Rust core stays thin.

The exception is RealmPulse combat data (`POST /api/combat` takes ready-made
JSON), so a file channel was added on the server for it: see
`docs/combat-file-channel.md`.

## What already works (M1)

```
wowrealmpulse scan                  # find clients and their SavedVariables
wowrealmpulse upload [--file PATH]  # upload a file (default: the freshest NearbySpy)
wowrealmpulse auto                  # upload fresh SVs of every client found
wowrealmpulse watch [--interval N]  # the same in a loop
wowrealmpulse combat [--file PATH]  # RealmPulse fights → /api/combat/sv (needs the rp_… key)
wowrealmpulse history               # local upload history
```

Verified against the live server: a 3.2 MB file → `done`, 10 243 records
(10 157 updated, 86 skipped); uploading the same file again returns `409` and
does not spend the limit.

## RealmPulse fights — the second channel

`NearbySpy.lua` goes to `/api/sv` (anonymously, the server parses it), while
fights go to `/api/combat/sv` with a **personal key** `rp_…` (site → profile →
API keys): the key identifies the owner of the runs. The response comes back
immediately with the counters
`runs / runs_new / runs_skipped / encounters / entries / spells`, there is
nothing to poll — the combat file is small.

`wowrealmpulse combat` takes the key from `--key`, otherwise from `RP_API_KEY`
(the same name the old `upload_combat.py` used), otherwise from
`WOWREALMPULSE_COMBAT_KEY`. In the window the key is entered in the settings and
the "Upload fights" button appears next to the `RealmPulse.lua` file;
auto-watch still uploads NearbySpy only.

⚠️ **A proxy in the environment breaks uploads.** If `HTTPS_PROXY` is set (for
example left over from another tool), `ureq` goes through it and gets
`Connection refused`. Check with `env | grep -i proxy`. For a local CLI run,
either unset the variables or add the site to `NO_PROXY`.

⚠️ **Building the window requires a system webview.** On Debian/Ubuntu without
`libwebkit2gtk-4.1-dev`, `cargo build` in `src-tauri` will not build; the core
and the CLI (`cargo test --workspace` in the root) do not depend on it —
`src-tauri` declares its own `[workspace]`.

## Server limits the client must respect

| What | Value | How the client handles it |
|---|---|---|
| File size | 128 MB | checked before uploading |
| Rate | 6/min and 10/hour per IP | local memory by `sha256`: an unchanged file is not uploaded |
| Duplicate | `409` by `sha256` | not an error: the file was already accepted, no repeat needed |

## Where the game is looked for

We do not "guess the path": we walk known locations and verify the structure
(`<root>/<flavour>/WTF/Account/<account>/SavedVariables`):

- **macOS**: `/Applications/World of Warcraft`, `~/Applications/…`,
  `~/Games/…`, `/Volumes/*/World of Warcraft`, `/Volumes/*/games/World of Warcraft`
  (external disks are the normal case);
- **Windows**: `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%ProgramW6432%` and
  `D:\…Z:\` (`World of Warcraft`, `Games\World of Warcraft`);
- **Linux**: `~/Games/…`, `~/.wine/drive_c/…`, Steam
  `steamapps/compatdata/*/pfx/drive_c/…`, Lutris prefixes.

A flavour is identified by the presence of `WTF`, not by the directory name, so
`_retail_`, `_forever_`, `_classic_era_`, `_ptr_` and future variants are picked
up without code changes.

Override for tests and unusual installations:

```
WOWREALMPULSE_ROOTS="/path/to/World of Warcraft"   # several — separated by ':' (';' on Windows)
WOWREALMPULSE_STATE=/path/state.json               # where to keep the history
```

## Building

```
rustup  # 1.75+ (verified on 1.100.1 Linux and 1.96.0 macOS)
cargo build --release
cargo test
```

Binary: `target/release/wowrealmpulse`. There is no cross-compilation — each OS
is built on its own machine (the same restriction is handled by the CI matrix for
the Tauri shell).

## Window (M2): Tauri 2 + Svelte 5

The same core, but with an interface: found clients, an "Upload" button,
per-stage progress, upload history and settings. A tray icon with "Open",
"Upload now" and "Quit"; auto-watch polls mtime every N seconds and uploads a
changed `NearbySpy.lua`.

```
src-tauri/            # window: commands, tray, watcher (its own cargo workspace)
├── src/lib.rs        # scan_clients / upload / history / settings_*
├── src/settings.rs   # settings.json next to state.json
├── src/watcher.rs    # mtime polling in a separate thread
└── tauri.conf.json   # beforeBuildCommand → ui/ (npm run build:ui)
ui/                   # front end: Svelte 5 (runes) + TypeScript + Vite
├── src/screens/      # "Status" and "Settings"
└── src/lib/          # serde struct types, invoke/listen wrappers, formatters
```

Why `src-tauri` is outside the root workspace: it needs the system WebView
libraries (webkit2gtk/gtk). Otherwise `cargo test` in the root would fail at the
GUI link step, even though the core and the CLI do not depend on it.

Build and checks:

```
npm install && npm install --prefix ui
npm run build:ui            # svelte-check + vite build → ui/dist

# Linux: webkit2gtk-4.1 is required; without these packages cargo check for the window fails
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev \
                 libayatana-appindicator3-dev librsvg2-dev patchelf
cd src-tauri && cargo check

npm run tauri dev           # window with front-end hot reload
npm run tauri build         # installers in src-tauri/target/release/bundle
```

The core and the CLI are still verified without the GUI: `cargo test --workspace`
in the root. CI (`.github/workflows/build.yml`) builds the window on
ubuntu-24.04, windows-latest and macos-latest through
`tauri-apps/tauri-action` and stores the bundles as artifacts.

Window settings live in `settings.json` in the OS data directory (next to
`state.json`): site address, auto-watch, interval, `rp_…` key. The key is used by
the combat file channel (`docs/combat-file-channel.md`): the "Upload fights"
button sits next to `RealmPulse.lua` in the status screen.

## Layout

```
desktop/
├── core/            # wowrealmpulse-core: discovery, upload, state
│   ├── src/
│   └── tests/       # 22 tests: client tree, history, live HTTP stub
├── cli/             # wowrealmpulse-cli: scan/upload/auto/watch/history subcommands
├── src-tauri/       # Tauri 2 window: commands, tray, auto-watch
└── ui/              # Svelte 5 + TypeScript + Vite
```

Planned next: installers in GitHub Releases and a `/download` page on the site
(M3).

# wowrealmpulse — выгрузка SavedVariables на foragerstats.com

Кроссплатформенное приложение (macOS / Windows / Linux), которое находит
установленный клиент World of Warcraft, читает `NearbySpy.lua` из
`WTF/Account/<аккаунт>/SavedVariables/` и отправляет его на сайт.

## Главное решение: клиент ничего не парсит

Разбор SavedVariables делает сервер (`POST /api/sv`, очередь `sv_jobs` на Go).
Клиент отправляет байты, получает `202` с `upload_id` + `sha256` и опрашивает
`/api/sv/status` до `done | failed`. Поэтому:

- в клиенте нет Lua-парсера — нет второй точки правды про раскладку записи v3
  (она живёт в аддоне, в `site/sv.go` и в `scripts/parse_nearbyspy.py`, четвёртая
  копия была бы лишней);
- исправление формата на сервере не требует обновления установленных клиентов;
- установщик остаётся маленьким, а Rust-ядро — тонким.

Исключение — бои RealmPulse (`POST /api/combat` принимает готовый JSON), поэтому
для них предлагается файловый канал на сервере: см. `docs/combat-file-channel.md`.

## Что уже работает (M1)

```
wowrealmpulse scan                  # найти клиенты и их SavedVariables
wowrealmpulse upload [--file PATH]  # отправить файл (по умолчанию самый свежий NearbySpy)
wowrealmpulse auto                  # отправить свежие SV всех найденных клиентов
wowrealmpulse watch [--interval N]  # то же в цикле
wowrealmpulse combat [--file PATH]  # бои RealmPulse → /api/combat/sv (нужен ключ rp_…)
wowrealmpulse history               # локальная история отправок
```

Проверено на живом сервере: файл 3.2 МБ → `done`, 10 243 записи (10 157
обновлено, 86 пропущено), повторная отправка того же файла даёт `409` и не
тратит лимит.

## Бои RealmPulse — второй канал

`NearbySpy.lua` уходит на `/api/sv` (анонимно, парсит сервер), а бои —
на `/api/combat/sv` с **персональным ключом** `rp_…` (сайт → профиль →
API-ключи): по ключу определяется владелец заходов. Ответ приходит сразу со
счётчиками `runs / runs_new / runs_skipped / encounters / entries / spells`,
опрашивать нечего — файл боёв маленький.

`wowrealmpulse combat` берёт ключ из `--key`, иначе из `RP_API_KEY`
(то же имя, что у старого `upload_combat.py`), иначе из `WOWREALMPULSE_COMBAT_KEY`.
В окне ключ вводится в настройках, кнопка «Выгрузить бои» появляется у файла
`RealmPulse.lua`; автослежение по-прежнему отправляет только NearbySpy.

⚠️ **Прокси в окружении ломает выгрузку.** Если задан `HTTPS_PROXY` (например,
оставшийся от другого инструмента), `ureq` ходит через него и получает
`Connection refused`. Проверка: `env | grep -i proxy`. Для локального запуска
CLI либо убрать переменные, либо добавить сайт в `NO_PROXY`.

⚠️ **Сборка окна требует системного webview.** На Debian/Ubuntu без
`libwebkit2gtk-4.1-dev` `cargo build` в `src-tauri` не соберётся; ядро и CLI
(`cargo test --workspace` в корне) от этого не зависят — `src-tauri` объявляет
собственный `[workspace]`.

## Лимиты сервера, которые клиент обязан уважать

| Что | Значение | Как клиент это учитывает |
|---|---|---|
| Размер файла | 128 МБ | проверка до отправки |
| Частота | 6/мин и 10/час на IP | локальная память по `sha256`: неизменённый файл не отправляется |
| Дубликат | `409` по `sha256` | не ошибка: файл уже принят, повтор не нужен |

## Где ищется игра

Не «угадываем путь», а перебираем известные места и проверяем структуру
(`<корень>/<флейвор>/WTF/Account/<аккаунт>/SavedVariables`):

- **macOS**: `/Applications/World of Warcraft`, `~/Applications/…`,
  `~/Games/…`, `/Volumes/*/World of Warcraft`, `/Volumes/*/games/World of Warcraft`
  (внешние диски — обычное дело);
- **Windows**: `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%ProgramW6432%` и
  `D:\…Z:\` (`World of Warcraft`, `Games\World of Warcraft`);
- **Linux**: `~/Games/…`, `~/.wine/drive_c/…`, Steam
  `steamapps/compatdata/*/pfx/drive_c/…`, Lutris-префиксы.

Флейвор определяется по наличию `WTF`, а не по имени каталога, поэтому
`_retail_`, `_forever_`, `_classic_era_`, `_ptr_` и будущие варианты
подхватываются без правок кода.

Переопределение для тестов и нестандартных установок:

```
WOWREALMPULSE_ROOTS="/путь/к/World of Warcraft"   # несколько — через ':' (';' в Windows)
WOWREALMPULSE_STATE=/путь/state.json              # где хранить историю
```

## Сборка

```
rustup  # 1.75+ (проверено на 1.100.1 Linux и 1.96.0 macOS)
cargo build --release
cargo test
```

Бинарь: `target/release/wowrealmpulse`. Кросс-компиляции нет — каждая ОС собирается
на своей (для Tauri-оболочки это же ограничение даёт CI-матрица).

## Окно (M2): Tauri 2 + Svelte 5

То же ядро, но с интерфейсом: найдённые клиенты, кнопка «Выгрузить»,
прогресс по стадиям, история отправок и настройки. Трей-иконка с пунктами
«Открыть», «Выгрузить сейчас», «Выход»; автослежение опрашивает mtime раз в
N секунд и выгружает изменившийся `NearbySpy.lua`.

```
src-tauri/          # окно: команды, трей, слежение (свой cargo-workspace)
├── src/lib.rs      # scan_clients / upload / history / settings_*
├── src/settings.rs # settings.json рядом с state.json
├── src/watcher.rs  # опрос mtime в отдельном потоке
└── tauri.conf.json # beforeBuildCommand → ui/ (npm run build:ui)
ui/                 # интерфейс: Svelte 5 (runes) + TypeScript + Vite
├── src/screens/    # «Статус» и «Настройки»
└── src/lib/        # типы serde-структур, обёртки invoke/listen, форматтеры
```

Почему `src-tauri` вне корневого workspace: ему нужны системные библиотеки
WebView (webkit2gtk/gtk). Иначе `cargo test` в корне падал бы на линковке GUI,
хотя ядро и CLI от него не зависят.

Сборка и проверки:

```
npm install && npm install --prefix ui
npm run build:ui            # svelte-check + vite build → ui/dist

# Linux: нужен webkit2gtk-4.1; без этих пакетов cargo check для окна не пройдёт
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev \
                 libayatana-appindicator3-dev librsvg2-dev patchelf
cd src-tauri && cargo check

npm run tauri dev           # окно с горячей перезагрузкой фронта
npm run tauri build         # установщики в src-tauri/target/release/bundle
```

Ядро и CLI по-прежнему проверяются без GUI: `cargo test --workspace` в корне.
CI (`.github/workflows/build.yml`) собирает окно на ubuntu-22.04,
windows-latest и macos-latest через `tauri-apps/tauri-action` и складывает
бандлы в артефакты.

Настройки окна — `settings.json` в каталоге данных ОС (рядом с `state.json`):
адрес сайта, автослежение, интервал, ключ `rp_…`. Ключ пока только хранится:
файловый канал боёв (`docs/combat-file-channel.md`) не готов, поэтому
RealmPulse в окне помечен «канал в разработке».

## Состав

```
desktop/
├── core/            # wowrealmpulse-core: discovery, upload, state
│   ├── src/
│   └── tests/       # 19 тестов: дерево клиентов, история, живой HTTP-стаб
├── cli/             # wowrealmpulse-cli: подкоманды scan/upload/auto/watch/history
├── src-tauri/       # окно Tauri 2: команды, трей, автослежение
└── ui/              # Svelte 5 + TypeScript + Vite
```

Дальше по плану: файловый канал для боёв (M1b), установщики в GitHub Releases
и страница `/download` на сайте (M3).

# wowsync — выгрузка SavedVariables на foragerstats.com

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
wowsync scan                  # найти клиенты и их SavedVariables
wowsync upload [--file PATH]  # отправить файл (по умолчанию самый свежий NearbySpy)
wowsync auto                  # отправить свежие SV всех найденных клиентов
wowsync watch [--interval N]  # то же в цикле
wowsync history               # локальная история отправок
```

Проверено на живом сервере: файл 3.2 МБ → `done`, 10 243 записи (10 157
обновлено, 86 пропущено), повторная отправка того же файла даёт `409` и не
тратит лимит.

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
WOWSYNC_ROOTS="/путь/к/World of Warcraft"   # несколько — через ':' (';' в Windows)
WOWSYNC_STATE=/путь/state.json              # где хранить историю
```

## Сборка

```
rustup  # 1.75+ (проверено на 1.100.1 Linux и 1.96.0 macOS)
cargo build --release
cargo test
```

Бинарь: `target/release/wowsync`. Кросс-компиляции нет — каждая ОС собирается
на своей (для Tauri-оболочки это же ограничение даёт CI-матрица).

## Состав

```
desktop/
├── core/            # wowsync-core: discovery, upload, state
│   ├── src/
│   └── tests/       # 19 тестов: дерево клиентов, история, живой HTTP-стаб
└── cli/             # wowsync-cli: подкоманды scan/upload/auto/watch/history
```

Дальше по плану: Tauri 2 + Svelte-оболочка (M2), файловый канал для боёв
(M1b), CI-матрица трёх ОС и установщики в GitHub Releases + страница
`/download` на сайте (M3).

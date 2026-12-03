# realmmpulse-gpui — окно RealmPulse на GPUI Kit

Порт оконного интерфейса RealmPulse с Tauri 2 + Svelte 5 на **GPUI Kit** (Rust,
GPU-отрисовка, без webview). Tauri-версия остаётся рабочим продуктом, пока этот
порт не догонит её по функциям.

## Почему отдельный воркспейс

`Cargo.toml` объявляет собственный `[workspace]`, как `src-tauri`: дерево
зависимостей тянет GTK/GPU-стек, и оно не должно попадать в `cargo test` крейтов
`core` и `cli`, которым положено собираться где угодно.

## Что уже есть (M1)

- окно 1180×940, тёмная тема, три вкладки: Статистика · Синхронизация · Настройки;
- **Статистика** — живые данные из `GET /api/stats` через `core::stats::fetch`:
  график онлайна по часам (AreaChart), уровни (BarChart), классы со стеком
  Альянс/Орда (пропорции через `flex_grow`), итоги, фракции, прайм-тайм;
- **Синхронизация** — список найденных клиентов WoW из `core::discovery::discover`
  (флейвор, аккаунт, свежий SV, размер, когда менялся);
- **Настройки** — только чтение: адрес сайта и часовой пояс графиков.

Сеть и обход файловой системы идут на background-исполнителе (`cx.background_spawn`),
UI обновляется на foreground через `this.update`; блокирующий `ureq` из ядра в UI
поток не попадает.

## Что дальше

| Шаг | Содержание |
|---|---|
| M2 | выгрузка через `core::upload::Uploader`, прогресс, история из `core::state::Store` |
| M3 | доводка статистики: подписи часов/уровней, теплокарта с днями недели |
| M4 | редактируемые настройки: адрес, ключ `rp_…`, интервал, папка игры (`rfd`) |
| M5 | трей, автозапуск, один экземпляр, уведомления |
| M6 | упаковка `.app`/`.dmg`, `.deb`/AppImage, MSI; CI по тегам |

## Сборка

```bash
# Linux: системные зависимости (проверены на Ubuntu 24.04 и Debian 12)
sudo apt install -y gcc g++ clang libfontconfig-dev libwayland-dev \
  libwebkit2gtk-4.1-dev libxkbcommon-x11-dev libx11-xcb-dev libssl-dev \
  libzstd-dev libasound2-dev vulkan-validationlayers libvulkan1

cargo build            # debug
cargo build --release  # профиль: lto, strip, opt-level=s
```

macOS: Xcode Command Line Tools (`xcode-select --install`), Metal. Windows:
MSVC-тулчейн + CMake.

## Проверка окна без дисплея

```bash
Xvfb :99 -screen 0 1500x1200x24 &
export DISPLAY=:99
./target/debug/realmpulse-gpui &
sleep 15
WID=$(xdotool search --name "^RealmPulse$" | head -1)
import -window "$WID" /tmp/shot.png
```

Скриншот проверять глазами: успешный `exit 0` ничего не говорит о том, что окно
нарисовалось.

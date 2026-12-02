#!/bin/bash
# Сборка wowrealmpulse.app на macOS из исходников, принесённых с dev-хоста.
#
# Почему без tauri-cli: на Маке нет node/npm (а tauri-cli ставится через npm
# или долгим cargo install). Фронт уже собран в ui/dist, а Tauri вшивает его
# через generate_context!() на этапе компиляции — значит достаточно
# `cargo build --release` и руками собранного .app.
#
# Ad-hoc подпись обязательна: на Apple Silicon неподписанный бандл не
# запустится. Карантина Gatekeeper у файлов, скопированных по scp, нет, поэтому
# приложение откроется без «неизвестный разработчик».
set -euo pipefail

ROOT="${1:-$HOME/wowrealmpulse-app}"
APP="$HOME/Applications/wowrealmpulse.app"

export PATH="$HOME/.cargo/bin:$PATH"
cd "$ROOT/src-tauri"

echo "=== сборка релиза (первый раз несколько минут) ==="
# --features custom-protocol обязателен: без него сборка считается dev-овой,
# фронт не вшивается и окно грузит localhost:1420 (белый экран).
cargo build --release --features custom-protocol 2>&1 | tail -5

BIN="$ROOT/src-tauri/target/release/wowrealmpulse"
if [ ! -f "$BIN" ]; then
  echo "ОШИБКА: нет бинаря $BIN" >&2
  exit 1
fi
echo "бинарь: $(ls -la "$BIN" | awk '{print $5}') байт"

echo "=== сборка .app ==="
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/wowrealmpulse"
cp "$ROOT/src-tauri/icons/icon.icns" "$APP/Contents/Resources/icon.icns" 2>/dev/null || true

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>wowrealmpulse</string>
  <key>CFBundleDisplayName</key><string>wowrealmpulse</string>
  <key>CFBundleExecutable</key><string>wowrealmpulse</string>
  <key>CFBundleIdentifier</key><string>com.foragerstats.wowrealmpulse</string>
  <key>CFBundleVersion</key><string>0.2.0</string>
  <key>CFBundleShortVersionString</key><string>0.2.0</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>icon.icns</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
</dict>
</plist>
PLIST

echo "=== ad-hoc подпись ==="
codesign --force --deep --sign - "$APP" 2>&1 | tail -3
codesign -dv "$APP" 2>&1 | head -3 || true

echo "=== готово ==="
echo "$APP"
du -sh "$APP" | awk '{print "размер:", $1}'

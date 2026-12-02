#!/bin/bash
# Build wowrealmpulse.app on macOS from sources brought over from the dev host.
#
# Why no tauri-cli: the Mac has no node/npm (and tauri-cli is installed either
# through npm or by a long cargo install). The front end is already built into
# ui/dist, and Tauri embeds it via generate_context!() at compile time — so a
# plain `cargo build --release` plus a hand-built .app is enough.
#
# An ad-hoc signature is mandatory: on Apple Silicon an unsigned bundle will not
# start. Files copied over scp carry no Gatekeeper quarantine, so the app opens
# without the "unidentified developer" prompt.
set -euo pipefail

ROOT="${1:-$HOME/wowrealmpulse-app}"
APP="$HOME/Applications/wowrealmpulse.app"

export PATH="$HOME/.cargo/bin:$PATH"
cd "$ROOT/src-tauri"

echo "=== release build (takes a few minutes the first time) ==="
# --features custom-protocol is mandatory: without it the build counts as a dev
# build, the front end is not embedded and the window loads localhost:1420
# (white screen).
cargo build --release --features custom-protocol 2>&1 | tail -5

BIN="$ROOT/src-tauri/target/release/wowrealmpulse"
if [ ! -f "$BIN" ]; then
  echo "ERROR: no binary at $BIN" >&2
  exit 1
fi
echo "binary: $(ls -la "$BIN" | awk '{print $5}') bytes"

echo "=== building the .app ==="
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/wowrealmpulse"
cp "$ROOT/src-tauri/icons/icon.icns" "$APP/Contents/Resources/icon.icns" 2>/dev/null || true

# Version comes from tauri.conf.json so the bundle never drifts from the release.
VERSION=$(python3 -c "import json;print(json.load(open('$ROOT/src-tauri/tauri.conf.json'))['version'])")

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>RealmPulse</string>
  <key>CFBundleDisplayName</key><string>RealmPulse</string>
  <key>CFBundleExecutable</key><string>wowrealmpulse</string>
  <key>CFBundleIdentifier</key><string>com.foragerstats.wowrealmpulse</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>icon.icns</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
</dict>
</plist>
PLIST

echo "=== ad-hoc signature ==="
codesign --force --deep --sign - "$APP" 2>&1 | tail -3
codesign -dv "$APP" 2>&1 | head -3 || true

echo "=== done ==="
echo "$APP"
du -sh "$APP" | awk '{print "size:", $1}'

#!/bin/bash
# Headless window check: release build + Xvfb + screenshot.
#
# Why: a white screen in Tauri produces neither errors in the Rust log nor
# entries in the system — the only way to be sure the front end actually rendered
# is to look at the pixels. Here the window is drawn into a virtual X server and
# the snapshot is taken by imagemagick.
set -uo pipefail

cd /work/src-tauri
export CARGO_TARGET_DIR=/root/tshot

echo "=== release build (assets are embedded only with custom-protocol) ==="
cargo build --release --features custom-protocol 2>&1 | tail -4
echo "BUILD_EXIT=${PIPESTATUS[0]}"

BIN=/root/tshot/release/wowrealmpulse
[ -f "$BIN" ] || BIN=/root/tshot/release/wowrealmpulse-desktop
echo "binary: $BIN"

echo "=== Xvfb ==="
Xvfb :99 -screen 0 1200x900x24 >/tmp/xvfb.log 2>&1 &
sleep 2
export DISPLAY=:99
export WEBKIT_DISABLE_COMPOSITING_MODE=1
export WOWREALMPULSE_STATE=/tmp/wowrealmpulse-state/state.json

"$BIN" >/tmp/app.log 2>&1 &
APP_PID=$!
sleep 12

echo "=== is the process alive? ==="
kill -0 "$APP_PID" 2>/dev/null && echo "alive (pid $APP_PID)" || echo "DEAD"
echo "=== application output ==="
head -20 /tmp/app.log

echo "=== screenshot ==="
import -window root /tmp/window.png 2>/dev/null && echo "taken: $(ls -la /tmp/window.png | awk '{print $5}') bytes" || echo "could not take it"
# Pixel statistics: if the screen is almost white, the UI did not render.
python3 - <<'PY' 2>/dev/null || true
try:
    from PIL import Image
    im = Image.open('/tmp/window.png').convert('RGB')
    px = list(im.getdata())
    n = len(px)
    white = sum(1 for r, g, b in px if r > 240 and g > 240 and b > 240)
    dark = sum(1 for r, g, b in px if r < 60 and g < 60 and b < 60)
    print(f"pixels: {n}, white {white*100//n}%, dark {dark*100//n}%")
except Exception as e:
    print("no PIL:", e)
PY

kill "$APP_PID" 2>/dev/null
echo "=== done ==="

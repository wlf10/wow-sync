#!/usr/bin/env bash
# Build the GPUI window and grab a screenshot from a virtual display.
#
# A successful exit code proves nothing: GPUI exits 0 even when the window is
# blank. The screenshot is the check, so this script always writes one.
set -euo pipefail

cd "$(dirname "$0")/.."

OUT="${1:-/tmp/realmstats-gpui.png}"
BIN="${BIN:-target/debug/realmstats-gpui}"

cargo build

if ! command -v Xvfb >/dev/null; then
  echo "Xvfb не установлен: sudo apt install -y xvfb imagemagick xdotool" >&2
  exit 1
fi

Xvfb :99 -screen 0 1500x1200x24 >/tmp/xvfb-gpui.log 2>&1 &
XVFB_PID=$!
trap 'kill "$XVFB_PID" 2>/dev/null || true' EXIT

sleep 2
export DISPLAY=:99

"$BIN" >/tmp/realmstats-gpui.log 2>&1 &
APP_PID=$!
trap 'kill "$APP_PID" 2>/dev/null || true; kill "$XVFB_PID" 2>/dev/null || true' EXIT

# The first frame waits for the stats request, so give it time.
for _ in $(seq 1 30); do
  if xdotool search --name "^RealmStats$" >/dev/null 2>&1; then
    break
  fi
  sleep 1
done

WID=$(xdotool search --name "^RealmStats$" | head -1)
if [ -z "${WID:-}" ]; then
  echo "окно не появилось, лог:" >&2
  tail -20 /tmp/realmstats-gpui.log >&2
  exit 1
fi

xdotool windowsize "$WID" 1400 1150 || true
xdotool windowmove "$WID" 0 0 || true
sleep 3
import -window "$WID" "$OUT"
echo "скриншот: $OUT"

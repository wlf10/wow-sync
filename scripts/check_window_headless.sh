#!/bin/bash
# Проверка окна без дисплея: релизная сборка + Xvfb + скриншот.
#
# Зачем: белый экран в Tauri не даёт ни ошибок в логе Rust, ни записей в
# системе — единственный способ убедиться, что фронт реально отрисовался, это
# посмотреть на пиксели. Здесь окно рисуется в виртуальном X-сервере, а снимок
# забирается imagemagick'ом.
set -uo pipefail

cd /work/src-tauri
export CARGO_TARGET_DIR=/root/tshot

echo "=== сборка релиза (assets вшиваются только с custom-protocol) ==="
cargo build --release --features custom-protocol 2>&1 | tail -4
echo "BUILD_EXIT=${PIPESTATUS[0]}"

BIN=/root/tshot/release/wowrealmpulse
[ -f "$BIN" ] || BIN=/root/tshot/release/wowrealmpulse-desktop
echo "бинарь: $BIN"

echo "=== Xvfb ==="
Xvfb :99 -screen 0 1200x900x24 >/tmp/xvfb.log 2>&1 &
sleep 2
export DISPLAY=:99
export WEBKIT_DISABLE_COMPOSITING_MODE=1
export WOWREALMPULSE_STATE=/tmp/wowrealmpulse-state/state.json

"$BIN" >/tmp/app.log 2>&1 &
APP_PID=$!
sleep 12

echo "=== процесс жив? ==="
kill -0 "$APP_PID" 2>/dev/null && echo "жив (pid $APP_PID)" || echo "УМЕР"
echo "=== вывод приложения ==="
head -20 /tmp/app.log

echo "=== скриншот ==="
import -window root /tmp/window.png 2>/dev/null && echo "снят: $(ls -la /tmp/window.png | awk '{print $5}') байт" || echo "не удалось снять"
# Пиксельная статистика: если экран почти белый, интерфейс не отрисовался.
python3 - <<'PY' 2>/dev/null || true
try:
    from PIL import Image
    im = Image.open('/tmp/window.png').convert('RGB')
    px = list(im.getdata())
    n = len(px)
    white = sum(1 for r, g, b in px if r > 240 and g > 240 and b > 240)
    dark = sum(1 for r, g, b in px if r < 60 and g < 60 and b < 60)
    print(f"пикселей: {n}, белых {white*100//n}%, тёмных {dark*100//n}%")
except Exception as e:
    print("PIL нет:", e)
PY

kill "$APP_PID" 2>/dev/null
echo "=== готово ==="

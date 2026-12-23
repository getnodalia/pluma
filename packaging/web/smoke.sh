#!/usr/bin/env bash
# Start a packaged web build in headless Chrome and check that the app comes up.
#
# Usage: packaging/web/smoke.sh pluma-web-<version>.zip
#
# Needs: unzip, python3 and Chrome or Chromium (CHROME=/path/to/chrome to choose one). The site is
# served from a sub-path, as getnodalia.com does. The app removes #pluma_loading once its first
# frame is up; it stays, with a message, when it can't start.
set -euo pipefail

ZIP="$(realpath "${1:?usage: smoke.sh pluma-web-<version>.zip}")"
CHROME="${CHROME:-$(command -v google-chrome || command -v chromium || command -v chromium-browser)}"
WORK="$(mktemp -d)"
trap 'kill "${SERVER:-}" 2>/dev/null || true; rm -rf "$WORK"' EXIT

mkdir -p "$WORK/site/pluma"
unzip -q "$ZIP" -d "$WORK"
mv "$WORK"/pluma-web-*/ "$WORK/site/pluma/web"
[[ -f "$WORK/site/pluma/web/index.html" ]] || { echo "error: no index.html in $ZIP" >&2; exit 1; }

# Hosts with a 25 MiB limit per file (Cloudflare Pages) must take every file.
BIG="$(find "$WORK/site" -type f -size +25600k)"
[[ -z "$BIG" ]] || { echo "error: over 25 MiB: $BIG" >&2; exit 1; }

PORT="${PORT:-8791}"
python3 -m http.server "$PORT" --bind 127.0.0.1 --directory "$WORK/site" >"$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 50); do curl -fsS -o /dev/null "http://127.0.0.1:$PORT/pluma/web/" 2>/dev/null && break; sleep 0.1; done

for query in "" "?webgl&lang=es"; do
  # Software rendering: runners have no GPU.
  timeout 180 "$CHROME" --headless=new --no-sandbox --user-data-dir="$WORK/profile" \
    --use-angle=swiftshader --enable-unsafe-swiftshader --window-size=1280,800 \
    --enable-logging=stderr --timeout=90000 --virtual-time-budget=60000 --dump-dom \
    "http://127.0.0.1:$PORT/pluma/web/$query" >"$WORK/dom.html" 2>"$WORK/chrome.log" || true
  if ! grep -q 'id="pluma_canvas"' "$WORK/dom.html" || grep -q 'id="pluma_loading"' "$WORK/dom.html"; then
    echo "error: Pluma did not start at /pluma/web/$query" >&2
    grep -o 'id="pluma_loading".*' "$WORK/dom.html" | head -5 >&2 || true
    grep CONSOLE "$WORK/chrome.log" | tail -20 >&2 || true
    exit 1
  fi
  echo "started: /pluma/web/$query"
done

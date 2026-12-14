#!/bin/bash
# Show the tracker in the browser: tracker/open.sh, Ctrl-C to stop. Served to this machine only, because a browser in a
# sandbox (Flatpak, Snap) may read index.html but not the data beside it.
set -euo pipefail
cd "$(dirname "$0")/.."
source ./env.sh
PORT="${PORT:-8427}"
[ -f $BUILD/tracker/data.js ] || { echo "no data yet: run tracker/run.sh" >&2; exit 1; }
open="$(command -v xdg-open || command -v open || true)"
echo "http://127.0.0.1:$PORT/"
[ -z "$open" ] || (sleep 1; "$open" "http://127.0.0.1:$PORT/" > /dev/null 2>&1) &
exec "$PY" -m http.server "$PORT" --bind 127.0.0.1 --directory $BUILD/tracker

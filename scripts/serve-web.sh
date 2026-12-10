#!/usr/bin/env bash
# Serve the fleet-dash web dashboard with live estate feeds.
#
# Mirrors the real feed files into dist/feeds/ every second (a plain
# copy - the browser fetches them same-origin) and serves dist/ on
# 127.0.0.1:8741. Same env overrides as the desktop live shell:
#   FRESCO_DASH_FEED, FRESCO_DASH_SYSCHECK_FILE,
#   FRESCO_DASH_DISCOVERY_FILE, FRESCO_DASH_BUDGET_FILE
#
# Usage: scripts/serve-web.sh  (from the repo root; builds dist/ if
# missing via trunk, then serves).

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CRATE="$HERE/../crates/fleet-dash"
DIST="$CRATE/dist"
HOME_DIR="${HOME:-/home/$USER}"

# Defaults identical to the desktop live shell.
PACING="${FRESCO_DASH_FEED:-$HOME_DIR/.local/state/fresco-game/pacing.csv}"
SYSCHECK="${FRESCO_DASH_SYSCHECK_FILE:-$HOME_DIR/.local/state/fleet/syscheck.txt}"
DISCOVERY="${FRESCO_DASH_DISCOVERY_FILE:-$HOME_DIR/.local/share/fleet/discovery/latest.md}"
BUDGET="${FRESCO_DASH_BUDGET_FILE:-$HOME_DIR/.local/share/fleet/budget.txt}"

if [ ! -f "$DIST/index.html" ]; then
    echo "dist/ missing - building with trunk..."
    (cd "$CRATE" && trunk build)
fi

mkdir -p "$DIST/feeds"

mirror() {
    # copy_if_exists SRC DST_NAME
    if [ -f "$1" ]; then
        cp "$1" "$DIST/feeds/$2" || true
    else
        : > "$DIST/feeds/$2" || true
    fi
}

echo "serving $DIST on 127.0.0.1:8741 (feeds mirror every 1s, Ctrl-C to stop)"
( cd "$DIST" && exec python3 -m http.server 8741 --bind 127.0.0.1 ) &
SERVER_PID=$!
trap 'kill "$SERVER_PID" 2>/dev/null || true' EXIT

while sleep 1; do
    mirror "$PACING" pacing.csv
    mirror "$SYSCHECK" syscheck.txt
    mirror "$DISCOVERY" latest.md
    mirror "$BUDGET" budget.txt
done

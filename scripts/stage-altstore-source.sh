#!/usr/bin/env bash
# Preserve the live AltStore Classic source JSON in web-v2/dist before deploy,
# or fetch the previously published source for release history merging.
# Usage: stage-altstore-source.sh [--allow-missing] [output-path]
set -euo pipefail

ALLOW_MISSING=0
if [ "${1:-}" = "--allow-missing" ]; then
    ALLOW_MISSING=1
    shift
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARGET="${1:-$ROOT/web-v2/dist/altstore.json}"
PRIMARY_URL="${ALTSTORE_PRIMARY_URL:-https://seedseeker.nerdcoder.xyz/altstore.json}"
FALLBACK_URL="${ALTSTORE_FALLBACK_URL:-https://github.com/rat-punchers/shpd-seed-seeker/releases/latest/download/altstore.json}"

validate_source_json() {
    python3 - "$1" <<'PY'
import json, sys
try:
    with open(sys.argv[1], encoding="utf-8") as handle:
        data = json.load(handle)
except (OSError, ValueError):
    raise SystemExit(1)
apps = data.get("apps") if isinstance(data, dict) else None
if not isinstance(apps, list) or not any(
    isinstance(a, dict) and isinstance(a.get("versions"), list) and a["versions"]
    for a in apps
):
    raise SystemExit(1)
PY
}

if [ -f "$TARGET" ]; then
    if validate_source_json "$TARGET"; then
        exit 0
    fi
    echo "error: existing $TARGET is not a valid AltStore source JSON" >&2
    exit 1
fi

if [ "${SKIP_ALTSTORE_FETCH:-0}" = "1" ]; then
    echo "warning: SKIP_ALTSTORE_FETCH=1 set; deploying without $TARGET" >&2
    exit 0
fi

TMP="$(mktemp "${TMPDIR:-/tmp}/altstore-source.XXXXXX")"
trap 'rm -f "$TMP"' EXIT

for URL in "$PRIMARY_URL" "$FALLBACK_URL"; do
    if curl -fsSL --connect-timeout 10 --max-time 30 "$URL" -o "$TMP" 2>/dev/null \
        && validate_source_json "$TMP" 2>/dev/null; then
        mkdir -p "$(dirname "$TARGET")"
        mv -f "$TMP" "$TARGET"
        echo "Staged $TARGET from $URL"
        exit 0
    fi
done

if [ "$ALLOW_MISSING" = "1" ]; then
    echo "No prior AltStore source found at primary or fallback URL; starting fresh."
    exit 0
fi

echo "error: could not fetch live altstore.json from $PRIMARY_URL or $FALLBACK_URL" >&2
echo "Set SKIP_ALTSTORE_FETCH=1 only if bootstrapping before the first AltStore release." >&2
exit 1

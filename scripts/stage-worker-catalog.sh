#!/usr/bin/env bash
# Ensure web/src/generated/catalog.json exists before `wrangler deploy` bundles
# web/worker/index.ts. Release deploy jobs run on a clean checkout with only the
# built web/dist artifact (without running build:wasm), while the worker
# transitively imports catalog.json via web/src/shared/game/catalog.ts.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARGET="$ROOT/web/src/generated/catalog.json"

SHPD_VERSION="$(python3 -c 'import pathlib, re, sys; text = pathlib.Path(sys.argv[1]).read_text(); print(re.search(r"SHPD_VERSION\s*=\s*\x27([^\x27]+)\x27", text).group(1))' "$ROOT/web/src/engine/constants.ts")"
SOURCE="$ROOT/android/app/src/main/assets/third_party/shattered-pixel-dungeon/catalog-v${SHPD_VERSION}.json"

if [ ! -f "$SOURCE" ]; then
    echo "error: catalog source not found at $SOURCE" >&2
    exit 1
fi

mkdir -p "$(dirname "$TARGET")"
cp "$SOURCE" "$TARGET"

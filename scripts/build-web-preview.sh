#!/usr/bin/env bash
set -euo pipefail

# GitHub Pages serves directories, while Cloudflare resolves extensionless HTML.
base="/${1:?repository name}/pr-${2:?PR number}/"
bun run --cwd web-v2 build --base "$base" --outDir dist-preview
cd web-v2/dist-preview
for route in analyze find find/advanced; do
  mkdir -p "$route"
  mv "$route.html" "$route/index.html"
done

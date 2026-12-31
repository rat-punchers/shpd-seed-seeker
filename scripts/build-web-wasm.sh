#!/usr/bin/env bash
# Builds the browser engine and copies its runtime assets into web/.
set -euo pipefail

repo_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
cd "$repo_root"

app_dir="$repo_root/web"

wasm_package="$app_dir/src/engine/pkg"
editor_package="$app_dir/src/engine/editor-pkg"
gpu_package="$app_dir/src/engine/gpu-pkg"
runtime_source="$repo_root/android/app/src/main/assets/third_party/shattered-pixel-dungeon"
runtime_destination="$app_dir/public/third_party/shattered-pixel-dungeon"

mkdir -p "$wasm_package"
wasm-pack build crates/seedfinder-wasm \
    --target web \
    --release \
    --out-dir "$wasm_package" \
    --out-name seedfinder

# The requirement editor alone: small enough to load before first render,
# while the engine module above stays lazy.
mkdir -p "$editor_package"
wasm-pack build crates/seedfinder-editor-wasm \
    --target web \
    --release \
    --out-dir "$editor_package" \
    --out-name seedfinder_editor

# WebGPU Stage-A screener: loaded lazily only when navigator.gpu exists and GPU is on.
mkdir -p "$gpu_package"
wasm-pack build crates/seedfinder-gpu-wasm \
    --target web \
    --release \
    --out-dir "$gpu_package" \
    --out-name seedfinder_gpu

mkdir -p "$runtime_destination" "$app_dir/src/generated" "$app_dir/public/licenses"
for asset in \
    items.png \
    item_icons.png \
    LICENSE.txt \
    ATTRIBUTION.md \
    ASSET_MANIFEST.json \
    catalog-v4.0.4.json
do
    cp "$runtime_source/$asset" "$runtime_destination/$asset"
done
if [[ -f "$app_dir/src/art/ATTRIBUTION.md" ]]; then
    printf '\n' >> "$runtime_destination/ATTRIBUTION.md"
    cat "$app_dir/src/art/ATTRIBUTION.md" >> "$runtime_destination/ATTRIBUTION.md"
fi
cp "$runtime_source/catalog-v4.0.4.json" "$app_dir/src/generated/catalog.json"
cp "$repo_root/COPYING" "$app_dir/public/licenses/COPYING.txt"
cp "$repo_root/NOTICE" "$app_dir/public/licenses/NOTICE.txt"

python3 "$repo_root/scripts/generate-sprite-bounds.py"

wasm_sha=$(python3 -c 'import hashlib, pathlib, sys; print(hashlib.sha256(pathlib.Path(sys.argv[1]).read_bytes()).hexdigest())' "$wasm_package/seedfinder_bg.wasm")
workspace_version=$(python3 -c 'import pathlib, re, sys; text = pathlib.Path(sys.argv[1]).read_text(); section = re.search(r"\[workspace\.package\]([\s\S]*?)(?:\r?\n\[|$)", text).group(1); print(re.search(r"^\s*version\s*=\s*\"([^\"]+)\"", section, re.M).group(1))' "$repo_root/Cargo.toml")
shpd_version=$(python3 -c 'import pathlib, re, sys; text = pathlib.Path(sys.argv[1]).read_text(); print(re.search(r"SHPD_VERSION\s*=\s*\x27([^\x27]+)\x27", text).group(1))' "$app_dir/src/engine/constants.ts")
printf '{"wasm":"%s","native":"native/%s/%s"}\n' "$wasm_sha" "$workspace_version" "$shpd_version" > "$app_dir/src/generated/cluster-engine.json"

echo "Built browser WASM package in $wasm_package"
echo "Built browser requirement-editor WASM package in $editor_package"
echo "Built browser WebGPU WASM package in $gpu_package"
echo "Copied Shattered Pixel Dungeon runtime assets to $runtime_destination"
echo "Copied generated catalog and license texts into web/"
echo "Generated sprite bounds into web/src/generated/sprite-bounds.json"

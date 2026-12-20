#!/usr/bin/env bash
# Fresh query-specific PGO on macOS arm64, then the warmed Java/native comparison.
set -euo pipefail
cd "$(dirname "$0")/../.."
export CARGO_TARGET_DIR="$PWD/target/benchmark"
mkdir -p "$CARGO_TARGET_DIR"
RAW=$(mktemp -d "$CARGO_TARGET_DIR/four-trinkets-profile-raw.XXXXXX")
PROFILE="$CARGO_TARGET_DIR/four-trinkets.profdata"
PROFDATA="$(rustc --print target-libdir)/../bin/llvm-profdata"
if [[ ! -x "$PROFDATA" ]]; then
    echo 'Install the matching LLVM tools: rustup component add llvm-tools' >&2
    exit 1
fi
# Prevent cc-rs from forwarding rustc's PGO flags to Apple Clang (whose LLVM
# profile ABI/format can differ from rustc's bundled LLVM).
C_NO_PGO="${CFLAGS:+$CFLAGS }-fno-profile-generate -fno-profile-use"
BUILD=(cargo build --locked --release --target aarch64-apple-darwin -p shpd-seedfinder-ffi --example match_benchmark)
BINARY="$CARGO_TARGET_DIR/aarch64-apple-darwin/release/examples/match_benchmark"
CFLAGS="$C_NO_PGO" RUSTFLAGS="-Cprofile-generate=$RAW" "${BUILD[@]}"
python3 tooling/benchmarks/four_trinkets.py --binary "$BINARY" --train --output "$RAW"
"$PROFDATA" merge -o "$PROFILE" "$RAW"/*.profraw
CFLAGS="$C_NO_PGO" RUSTFLAGS="-Cprofile-use=$PROFILE" "${BUILD[@]}"
bash tooling/java-finder/build.sh
exec python3 tooling/benchmarks/four_trinkets.py --binary "$BINARY" "$@"

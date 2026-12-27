#!/usr/bin/env bash
# Pack a prebuilt CLI and quick.py into one archive, so a benchmark machine
# only needs Python 3. Prints the archive's path.
#   pack-quick.sh          this machine
#   pack-quick.sh linux    Linux x86-64 with AVX2, cross-compiled (needs uv)
set -euo pipefail
cd "$(dirname "$0")/../.."
BUILD=(--locked --release -p shpd-seedfinder-cli)
export CARGO_TARGET_DIR="$PWD/target"
case "${1:-host}" in
host)
    TARGET=$(rustc -vV | sed -n 's/^host: //p')
    cargo build "${BUILD[@]}" --target "$TARGET"
    ;;
linux)
    TARGET=x86_64-unknown-linux-gnu
    rustup target add "$TARGET"
    # The same CPU level as the released AVX2 build; glibc 2.31 or newer.
    RUSTFLAGS=-Ctarget-cpu=x86-64-v3 uvx --from cargo-zigbuild --with ziglang \
        cargo-zigbuild zigbuild "${BUILD[@]}" --target "$TARGET.2.31"
    ;;
*)
    echo "usage: $0 [host|linux]" >&2
    exit 2
    ;;
esac
NAME="seed-seeker-bench-$TARGET"
rm -rf "target/$NAME"
mkdir "target/$NAME"
cp "target/$TARGET/release/seed-seeker" tooling/benchmarks/quick.py "target/$NAME/"
COPYFILE_DISABLE=1 tar --no-xattrs -czf "target/$NAME.tar.gz" -C target "$NAME"
echo "$PWD/target/$NAME.tar.gz"

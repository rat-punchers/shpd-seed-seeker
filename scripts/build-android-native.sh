#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
OUTPUT=${1:-"$ROOT/android/app/build/generated/jniLibs"}
# Space-separated ABI list. Release jobs publish one APK per ABI; pull-request
# CI builds arm64 only. Local builds default to both architectures.
ABIS=${ANDROID_ABIS:-"arm64-v8a x86_64"}

if [ -n "${ANDROID_NDK_HOME:-}" ]; then
    NDK=$ANDROID_NDK_HOME
elif [ -n "${ANDROID_HOME:-}" ]; then
    NDK=$ANDROID_HOME/ndk/28.2.13676358
elif [ -d "$HOME/Library/Android/sdk/ndk/28.2.13676358" ]; then
    NDK=$HOME/Library/Android/sdk/ndk/28.2.13676358
else
    echo "Set ANDROID_NDK_HOME to Android NDK 28.2.13676358" >&2
    exit 1
fi

case "$(uname -s)" in
    Darwin) HOST=darwin-x86_64 ;;
    Linux) HOST=linux-x86_64 ;;
    *) echo "Unsupported NDK host" >&2; exit 1 ;;
esac

TOOLCHAIN=$NDK/toolchains/llvm/prebuilt/$HOST/bin

cd "$ROOT"
# Keep Android artifacts local to this checkout, even when target/ is shared
# with another worktree. Copy from the same explicit directory Cargo builds.
ANDROID_TARGET_DIR="$ROOT/android/build/rust-jni"
# Drop ABIs left over from a previous, wider run so the packaged set is
# exactly $ABIS.
rm -rf "$OUTPUT"

# rustc 1.94/LLVM 21.1.8 miscompiles the deterministic generator at O3 on
# Android AArch64 (the scalar seed-1 City prefix diverges). Pin O2 on older
# toolchains (< 1.99.0) and enable O3 on rustc >= 1.99.0 unless explicitly
# overridden via ANDROID_RUST_OPT_LEVEL. One resolved opt-level governs both
# shipped ABIs so Android results stay consistent.
resolve_android_opt_level() {
    if [ -n "${ANDROID_RUST_OPT_LEVEL:-}" ]; then
        printf '%s\n' "$ANDROID_RUST_OPT_LEVEL"
        return
    fi
    RUSTC_VER=$(rustc --version 2>/dev/null | awk '{print $2}')
    RUSTC_MAJOR=$(printf '%s' "$RUSTC_VER" | awk -F'[.-]' '{print $1}')
    RUSTC_MINOR=$(printf '%s' "$RUSTC_VER" | awk -F'[.-]' '{print $2}')
    case "$RUSTC_MAJOR:$RUSTC_MINOR" in
        *[!0-9:]* | :* | *:)
            printf '2\n'
            return
            ;;
    esac
    if [ "$RUSTC_MAJOR" -gt 1 ] || { [ "$RUSTC_MAJOR" -eq 1 ] && [ "$RUSTC_MINOR" -ge 99 ]; }; then
        printf '3\n'
    else
        printf '2\n'
    fi
}

OPT_LEVEL=$(resolve_android_opt_level)

for ABI in $ABIS; do
    case "$ABI" in
        arm64-v8a)
            TRIPLE=aarch64-linux-android
            LINKER=CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER
            CLANG=aarch64-linux-android21-clang
            ;;
        x86_64)
            TRIPLE=x86_64-linux-android
            LINKER=CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER
            CLANG=x86_64-linux-android21-clang
            ;;
        *)
            echo "Unknown Android ABI: $ABI" >&2
            exit 1
            ;;
    esac
    # rustls uses ring, whose C and assembly sources need the same NDK
    # toolchain as the Rust linker. Keep host build scripts on the host tools.
    TARGET_ENV=$(printf '%s' "$TRIPLE" | tr '-' '_')
    env CARGO_PROFILE_RELEASE_OPT_LEVEL="$OPT_LEVEL" \
        "CC_$TARGET_ENV=$TOOLCHAIN/$CLANG" \
        "AR_$TARGET_ENV=$TOOLCHAIN/llvm-ar" \
        "$LINKER=$TOOLCHAIN/$CLANG" \
        cargo build --locked --release -p shpd-seedfinder-jni --target "$TRIPLE" \
        --target-dir "$ANDROID_TARGET_DIR"
    sh "$ROOT/scripts/check-android-jni.sh" "$TOOLCHAIN/llvm-nm" \
        "$ANDROID_TARGET_DIR/$TRIPLE/release/libshpd_seedfinder.so"
    mkdir -p "$OUTPUT/$ABI"
    cp "$ANDROID_TARGET_DIR/$TRIPLE/release/libshpd_seedfinder.so" \
        "$OUTPUT/$ABI/libshpd_seedfinder.so"
done

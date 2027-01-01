#!/bin/sh
#
# ==============================================================================
#   Seed Seeker CLI Installer
# ==============================================================================
#
# Install the latest stable `seed-seeker` CLI on Linux or macOS:
#
#   curl -fsSL https://raw.githubusercontent.com/rat-punchers/shpd-seed-seeker/main/install.sh | sh
#
# Manual download (with SHA256SUMS.txt):
#   https://github.com/rat-punchers/shpd-seed-seeker/releases/latest
#
# Update an existing install anytime:
#   seed-seeker update
#
# Report issues:
#   https://github.com/rat-punchers/shpd-seed-seeker/issues
#
# ==============================================================================
#   Options
# ==============================================================================
#
#   SEED_SEEKER_INSTALL_DIR   Absolute directory for the binary
#                             (default: "$HOME/.local/bin")
#   NO_COLOR                  Set to any non-empty value to disable colors
#
# Example:
#   curl -fsSL https://raw.githubusercontent.com/rat-punchers/shpd-seed-seeker/main/install.sh \
#     | SEED_SEEKER_INSTALL_DIR="$HOME/bin" sh
#
# ==============================================================================
#   Source Code
# ==============================================================================
#
# Wrapped in a function and called on the last line so a cut-off download
# never runs half a script. Written in POSIX `sh` so `seed-seeker update`
# can also run this exact embedded file.

install_seed_seeker() (
    set -eu

    releases="https://github.com/rat-punchers/shpd-seed-seeker/releases"

    # Optional terminal colors (only when stderr is an interactive terminal).
    title='' green='' red='' reset=''
    if [ -t 2 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-}" != dumb ]; then
        title=$(printf '\033[1;38;2;255;255;68m')
        green=$(printf '\033[38;2;51;187;51m')
        red=$(printf '\033[1;38;2;255;113;113m')
        reset=$(printf '\033[0m')
    fi

    fail() {
        printf '%sseed-seeker:%s %s\n' "$red" "$reset" "$*" >&2
        exit 1
    }

    # HTTPS-only curl wrapper (ignores ~/.curlrc, retries transient errors).
    fetch() {
        curl -q -fsSL \
            --proto '=https' \
            --proto-redir '=https' \
            --connect-timeout 15 \
            --max-time 180 \
            --retry 2 \
            "$@"
    }

    # --------------------------------------------------------------------------
    # Detect OS and CPU architecture
    # --------------------------------------------------------------------------
    echo "-- Checking your machine..." >&2

    case $(uname -s) in
        Linux)  platform=unknown-linux-gnu ;;
        Darwin) platform=apple-darwin ;;
        *)      fail "Use Linux or macOS, or download a release from $releases/latest." ;;
    esac

    case $(uname -m) in
        arm64|aarch64) arch=aarch64 ;;
        x86_64|amd64)  arch=x86_64 ;;
        *)             fail "Unsupported CPU architecture: $(uname -m)" ;;
    esac

    # On Apple Silicon Macs running inside Rosetta 2, prefer the native binary.
    if [ "$platform" = apple-darwin ]; then
        if [ "$(sysctl -in sysctl.proc_translated 2>/dev/null || :)" = 1 ]; then
            arch=aarch64
        fi
    fi

    # --------------------------------------------------------------------------
    # Check required system tools
    # --------------------------------------------------------------------------
    echo "-- Checking required tools..." >&2

    for tool in curl tar awk mktemp; do
        command -v "$tool" >/dev/null 2>&1 || fail "Please install $tool first."
    done

    if command -v sha256sum >/dev/null 2>&1; then
        checksum() { sha256sum "$1"; }
    elif command -v shasum >/dev/null 2>&1; then
        checksum() { shasum -a 256 "$1"; }
    else
        fail 'Install sha256sum or shasum to verify the release.'
    fi

    # --------------------------------------------------------------------------
    # Resolve install path and release version
    # --------------------------------------------------------------------------
    variant=''

    if [ "$#" = 0 ]; then
        dir=${SEED_SEEKER_INSTALL_DIR:-"$HOME/.local/bin"}
        case $dir in
            /*) ;;
            *)  fail 'SEED_SEEKER_INSTALL_DIR must be an absolute path.' ;;
        esac
        dest="$dir/seed-seeker"

        echo "-- Finding the latest Seed Seeker release..." >&2
        url=$(fetch -I -o /dev/null -w '%{url_effective}' "$releases/latest") ||
            fail 'Could not check GitHub for the latest release.'
        tag=${url#"$releases/tag/"}
    elif [ "$#" = 4 ] && [ "$1" = --update ]; then
        # Called internally by `seed-seeker update` with the verified tag.
        tag=$2
        dest=$3
        dir=${dest%/*}
        if [ "$4" = avx2 ] && [ "$arch" = x86_64 ]; then
            variant=-avx2
        fi
    else
        fail 'Run the installer without arguments.'
    fi

    # Confirm the tag is a plain stable version like v0.27.0.
    case $tag in
        *[!v0-9.]*) fail 'Invalid release tag.' ;;
    esac
    printf '%s\n' "$tag" | LC_ALL=C grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' ||
        fail 'GitHub did not return a stable release tag.'

    asset="seed-seeker-cli-$tag-$arch-$platform$variant.tar.gz"
    base="$releases/download/$tag"
    printf '%sSeed Seeker %s%s  ·  %s-%s%s\n' "$title" "$tag" "$reset" "$arch" "$platform" "$variant" >&2

    # --------------------------------------------------------------------------
    # Prepare install directory and temporary staging folder
    # --------------------------------------------------------------------------
    echo "-- Preparing install directory ($dir)..." >&2

    mkdir -p "$dir" || fail "Cannot create $dir."

    if [ -L "$dest" ]; then
        fail "Refusing to replace a symlink at $dest."
    fi
    if [ -e "$dest" ] && [ ! -f "$dest" ]; then
        fail "Refusing to replace a non-file at $dest."
    fi

    # Stage inside $dir so the final move is an atomic same-filesystem rename.
    stage=$(mktemp -d "$dir/.seed-seeker.XXXXXXXX") ||
        fail "Cannot write to $dir. Check permissions."
    trap 'rm -rf "$stage"' EXIT
    trap 'exit 1' HUP INT TERM

    # --------------------------------------------------------------------------
    # Download checksums and release archive
    # --------------------------------------------------------------------------
    echo "-- Downloading checksums for $tag..." >&2

    fetch -o "$stage/sums" "$base/SHA256SUMS.txt" ||
        fail "Cannot download checksums for $tag."

    expected=$(awk -v file="$asset" '$2 == file && NF == 2 {print $1}' "$stage/sums")
    if [ "${#expected}" != 64 ]; then
        fail "Missing or invalid checksum for $asset."
    fi
    case $expected in
        *[!0-9a-f]*) fail 'Invalid release checksum.' ;;
    esac

    echo "-- Downloading $asset..." >&2

    fetch -o "$stage/cli.tar.gz" "$base/$asset" ||
        fail "Cannot download $asset."

    # --------------------------------------------------------------------------
    # Verify SHA-256 checksum
    # --------------------------------------------------------------------------
    echo "-- Verifying SHA-256 checksum..." >&2

    actual=$(checksum "$stage/cli.tar.gz") || fail 'Could not calculate SHA-256.'
    if [ "${actual%% *}" != "$expected" ]; then
        fail 'SHA-256 mismatch. Installation cancelled.'
    fi

    # --------------------------------------------------------------------------
    # Unpack, test, and install
    # --------------------------------------------------------------------------
    echo "-- Unpacking and testing seed-seeker..." >&2

    tar -xOzf "$stage/cli.tar.gz" seed-seeker > "$stage/seed-seeker" ||
        fail 'Cannot unpack the CLI.'
    chmod 755 "$stage/seed-seeker"

    version=$("$stage/seed-seeker" --version) ||
        fail 'This binary cannot run on this system.'
    case $version in
        "seed-seeker ${tag#v} "*) ;;
        *) fail 'Unexpected CLI version in archive.' ;;
    esac

    echo "-- Installing to $dest..." >&2

    mv -f "$stage/seed-seeker" "$dest" || fail "Cannot replace $dest."
    printf '%sInstalled%s  %s\n' "$green" "$reset" "$dest" >&2

    # --------------------------------------------------------------------------
    # Check PATH and print next steps (fresh installs only)
    # --------------------------------------------------------------------------
    if [ "$#" = 0 ]; then
        echo "-- Checking your PATH..." >&2

        if [ "$(command -v seed-seeker || :)" = "$dest" ]; then
            printf 'Run %sseed-seeker --help%s to get started.\n' "$title" "$reset" >&2
        else
            printf 'To use this copy, add %s to the front of PATH.\n' "$dir" >&2
            if [ "$dir" = "$HOME/.local/bin" ]; then
                # shellcheck disable=SC2016 # Print the command for the next shell.
                printf '  export PATH="$HOME/.local/bin:$PATH"\n' >&2
            fi
        fi
    fi
)

install_seed_seeker "$@"

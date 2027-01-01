#!/bin/sh
#
# ==============================================================================
#   Seed Seeker CLI Installer
# ==============================================================================
#
# This script installs the latest stable release of the `seed-seeker` CLI on
# Linux or macOS by running:
#
#   curl -fsSL https://raw.githubusercontent.com/rat-punchers/shpd-seed-seeker/main/install.sh | sh
#
# Prefer to install manually? Download a release archive and verify it against
# SHA256SUMS.txt from:
#   https://github.com/rat-punchers/shpd-seed-seeker/releases/latest
#
# Already installed? Update in place anytime without re-running this script:
#   seed-seeker update
#
# Report bugs or issues on GitHub:
#   https://github.com/rat-punchers/shpd-seed-seeker/issues
#
# ==============================================================================
#   Options
# ==============================================================================
#
# You can customize the install with environment variables:
#
#   SEED_SEEKER_INSTALL_DIR   Absolute path for the binary
#                             (default: "$HOME/.local/bin")
#   NO_COLOR                  Set to any non-empty value to disable colors
#
# Example:
#   curl -fsSL https://raw.githubusercontent.com/rat-punchers/shpd-seed-seeker/main/install.sh \
#     | SEED_SEEKER_INSTALL_DIR="$HOME/bin" sh
#
# Note: The `seed-seeker` CLI also embeds this exact script for `seed-seeker
# update`, so it stays strictly POSIX `sh` with no external dependencies beyond
# standard system tools.
#
# ==============================================================================
#   Source Code Walkthrough
# ==============================================================================
#
# Everything below is heavily commented so you can audit every step before
# running it. We wrap the entire script in a function and invoke it only on
# the very last line: if `curl` is interrupted mid-download, `sh` will never
# execute a partial script.

install_seed_seeker() (
    # Exit immediately on any command failure (`-e`) or unset variable (`-u`).
    set -eu

    releases=https://github.com/rat-punchers/shpd-seed-seeker/releases

    # --------------------------------------------------------------------------
    # 1. Terminal colors and helper functions
    # --------------------------------------------------------------------------
    # Enable colored status messages only when stderr is a real terminal and
    # colors have not been disabled.
    title='' green='' red='' reset=''
    if [ -t 2 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-}" != dumb ]; then
        title=$(printf '\033[1;38;2;255;255;68m')
        green=$(printf '\033[38;2;51;187;51m')
        red=$(printf '\033[1;38;2;255;113;113m')
        reset=$(printf '\033[0m')
    fi

    # Print an error message to stderr and abort.
    fail() {
        printf '%sseed-seeker:%s %s\n' "$red" "$reset" "$*" >&2
        exit 1
    }

    # Wrapper around `curl` that enforces HTTPS (including redirects), ignores
    # any user `~/.curlrc` (`-q`), and retries transient network errors.
    fetch() {
        curl -q -fsSL --proto '=https' --proto-redir '=https' --connect-timeout 15 \
            --max-time 180 --retry 2 "$@"
    }

    # --------------------------------------------------------------------------
    # 2. Detect your operating system and CPU architecture
    # --------------------------------------------------------------------------
    # Map `uname` output to the target triples published on GitHub Releases.
    case $(uname -s) in
        Linux) platform=unknown-linux-gnu ;;
        Darwin) platform=apple-darwin ;;
        *) fail "Use Linux or macOS, or download a release from $releases/latest." ;;
    esac

    case $(uname -m) in
        arm64|aarch64) arch=aarch64 ;;
        x86_64|amd64) arch=x86_64 ;;
        *) fail "Unsupported CPU architecture: $(uname -m)" ;;
    esac

    # On Apple Silicon Macs running inside a Rosetta 2 shell, `uname -m`
    # reports `x86_64`. Prefer the native `aarch64` binary when Rosetta is
    # detected so searches run at full speed.
    if [ "$platform" = apple-darwin ] && [ "$(sysctl -in sysctl.proc_translated 2>/dev/null || :)" = 1 ]; then
        arch=aarch64
    fi

    # --------------------------------------------------------------------------
    # 3. Verify required system tools
    # --------------------------------------------------------------------------
    # Check for every tool we need up front before touching the network or disk.
    for tool in curl tar awk mktemp; do
        command -v "$tool" >/dev/null 2>&1 || fail "Please install $tool first."
    done

    # Use `sha256sum` (Linux/coreutils) or `shasum -a 256` (macOS) to verify
    # the downloaded archive before extracting anything.
    if command -v sha256sum >/dev/null 2>&1; then
        checksum() { sha256sum "$1"; }
    elif command -v shasum >/dev/null 2>&1; then
        checksum() { shasum -a 256 "$1"; }
    else
        fail 'Install sha256sum or shasum to verify the release.'
    fi

    # --------------------------------------------------------------------------
    # 4. Determine install location and target release tag
    # --------------------------------------------------------------------------
    # Normal installs run with no arguments and look up the latest stable tag
    # via GitHub's `/releases/latest` redirect (which skips drafts and
    # prereleases and requires no API token).
    #
    # Self-updates from `seed-seeker update` pass `--update <tag> <dest> <variant>`
    # after comparing versions in the running CLI.
    variant=
    if [ "$#" = 0 ]; then
        dir=${SEED_SEEKER_INSTALL_DIR:-"$HOME/.local/bin"}
        case $dir in /*) ;; *) fail 'SEED_SEEKER_INSTALL_DIR must be an absolute path.' ;; esac
        dest=$dir/seed-seeker
        url=$(fetch -I -o /dev/null -w '%{url_effective}' "$releases/latest") ||
            fail 'Could not check GitHub for the latest release.'
        tag=${url#"$releases/tag/"}
    elif [ "$#" = 4 ] && [ "$1" = --update ]; then
        tag=$2
        dest=$3
        dir=${dest%/*}
        if [ "$4" = avx2 ] && [ "$arch" = x86_64 ]; then variant=-avx2; fi
    else
        fail 'Run the installer without arguments.'
    fi

    # Sanity-check the release tag before building any download URLs.
    case $tag in *[!v0-9.]*) fail 'Invalid release tag.' ;; esac
    printf '%s\n' "$tag" | LC_ALL=C grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' ||
        fail 'GitHub did not return a stable release tag.'

    asset="seed-seeker-cli-$tag-$arch-$platform$variant.tar.gz"
    base=$releases/download/$tag
    printf '%sSeed Seeker %s%s  ·  %s-%s%s\n' "$title" "$tag" "$reset" "$arch" "$platform" "$variant" >&2

    # --------------------------------------------------------------------------
    # 5. Prepare a temporary staging directory
    # --------------------------------------------------------------------------
    # Create the install directory if it does not exist yet, and refuse to
    # clobber a symlink or directory at the target path.
    mkdir -p "$dir" || fail "Cannot create $dir."
    if [ -L "$dest" ] || { [ -e "$dest" ] && [ ! -f "$dest" ]; }; then
        fail "Refusing to replace a symlink or non-file at $dest."
    fi

    # Stage downloads in a private temp directory inside `$dir` so the final
    # `mv` is an atomic same-filesystem rename. Always clean it up on exit.
    stage=$(mktemp -d "$dir/.seed-seeker.XXXXXXXX") || fail "Cannot write to $dir. Check permissions."
    trap 'rm -rf "$stage"' EXIT
    trap 'exit 1' HUP INT TERM

    # --------------------------------------------------------------------------
    # 6. Download the release archive and verify its SHA-256 checksum
    # --------------------------------------------------------------------------
    # Fetch the release's SHA256SUMS.txt first and extract the expected 64-char
    # lowercase hex digest for our exact archive filename.
    fetch -o "$stage/sums" "$base/SHA256SUMS.txt" || fail "Cannot download checksums for $tag."
    expected=$(awk -v file="$asset" '$2 == file && NF == 2 {print $1}' "$stage/sums")
    case $expected in *[!0-9a-f]*) fail 'Invalid release checksum.' ;; esac
    [ "${#expected}" = 64 ] || fail "Missing or invalid checksum for $asset."

    # Download the tarball and abort before unpacking if the checksum differs.
    fetch -o "$stage/cli.tar.gz" "$base/$asset" || fail "Cannot download $asset."
    actual=$(checksum "$stage/cli.tar.gz") || fail 'Could not calculate SHA-256.'
    [ "${actual%% *}" = "$expected" ] || fail 'SHA-256 mismatch. Installation cancelled.'

    # --------------------------------------------------------------------------
    # 7. Extract, smoke-test, and install atomically
    # --------------------------------------------------------------------------
    # Extract only the `seed-seeker` binary to stdout so archive paths or
    # extra files cannot be written outside our staging directory.
    tar -xOzf "$stage/cli.tar.gz" seed-seeker > "$stage/seed-seeker" || fail 'Cannot unpack the CLI.'
    chmod 755 "$stage/seed-seeker"

    # Run the staged binary before moving it into place to confirm it executes
    # on this machine and reports the release version we asked for.
    version=$("$stage/seed-seeker" --version) || fail 'This binary cannot run on this system.'
    case $version in "seed-seeker ${tag#v} "*) ;; *) fail 'Unexpected CLI version in archive.' ;; esac

    # Atomically replace the destination binary.
    mv -f "$stage/seed-seeker" "$dest" || fail "Cannot replace $dest."
    printf '%sInstalled%s  %s\n' "$green" "$reset" "$dest" >&2

    # --------------------------------------------------------------------------
    # 8. Show next steps and PATH guidance (fresh installs only)
    # --------------------------------------------------------------------------
    if [ "$#" = 0 ]; then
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

# Run only after the entire file has been parsed.
install_seed_seeker "$@"

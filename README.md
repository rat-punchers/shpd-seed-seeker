<p align="center">
  <img alt="Seed Seeker app icon" src="assets/icon/seed-seeker-square.svg" width="128" height="128">
</p>

<h1 align="center">Seed Seeker</h1>

<p align="center">
  <a href="https://github.com/rat-punchers/shpd-seed-seeker/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/rat-punchers/shpd-seed-seeker/actions/workflows/ci.yml/badge.svg"></a>
  <a href="COPYING"><img alt="License: GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg"></a>
</p>

An extremely fast seed finder for [Shattered Pixel Dungeon](https://shatteredpixel.com/),
written in Rust — with native apps for Android, iOS, Linux, macOS, and Windows.

**[Try it in your browser →](https://seedseeker.nerdcoder.xyz/)**

<p align="center">
  <img alt="Seeds searched per second. Four trinkets with grass on floor 4 and a dark garden on floor 7: Seed Seeker on an RTX 5090 9.4 billion, Java on a 16 vCPU EPYC 508,339, about 18,600 times faster. +5 Crossbow through floor 19, both on the 16 vCPU EPYC: Seed Seeker 94,784, Java 1,499, 63.2 times faster. Separate bar scales." src="assets/benchmark.svg">
</p>

<p align="center">
  <i>Seeds searched per second</i>
</p>

- ⚡️ **63.2–18,600× faster** than Java seed finders
- 🚀 **Up to 9.4 billion seeds/second** with [GPU acceleration](docs/gpu-benchmark.md) on an RTX 5090
- 🔍 **Rich queries**: multiple requirements across melee and thrown weapons, armor, wands, and rings
- 🔗 **Share links**: short links to share your search
- 📅 **Daily scouting**: scout today’s UTC daily run, or choose a past or future date
- 🗺️ **Interactive maps**: explore fullscreen floors and the Imp Vault, reveal secrets, and find the Rat King
- 📱 **Native apps**: Material 3, GTK 4 and libadwaita, SwiftUI, WinUI 3

## Table of contents

1. [Getting started](#getting-started)
1. [Search queries](#search-queries)
1. [Benchmarks](#benchmarks)
1. [Development](#development)
1. [Acknowledgements](#acknowledgements)
1. [License and identity](#license-and-identity)

## Getting started<a id="getting-started"></a>

### Install the CLI

```sh
curl -fsSL https://raw.githubusercontent.com/rat-punchers/shpd-seed-seeker/main/install.sh | sh
```

On Linux and macOS, the installer checks the latest release’s SHA-256 checksum
and installs to `~/.local/bin`. Run `seed-seeker update` to upgrade or
`seed-seeker update --check` to check only.

### Web app

Run searches directly at
[seedseeker.nerdcoder.xyz](https://seedseeker.nerdcoder.xyz/).

### Search together on a LAN or tailnet

Use **Environments** to share a search across desktops, phones, and VPSes with combined
seeds/s and one match list. All native apps (macOS, Linux, Windows, Android, iOS) host
directly via **Environments → Control → Host on this device → Start hosting** — helpers on
your LAN or Tailnet discover and join immediately without pairing codes. Or from CLI:

```sh
seed-seeker --cluster-controller --host 0.0.0.0 --items query.json
seed-seeker --cluster-worker --name VPS --workers 2   # auto-discovers, or pass --host IP
```

Native app controllers keep local GPU Stage-A screening when local scanning is on (idle
when off); CLI `--cluster-controller` and native helpers run CPU workers only. Browser
helpers also screen seeds with WebGPU when it is faster. For browser
helpers or controllers, run the optional Bun web host (`bun run cluster` or
`seed-seeker-host.tar.gz`). See [docs/cluster.md](docs/cluster.md) for setup details.

### Download a release

Binaries are published on the [GitHub Releases page](https://github.com/rat-punchers/shpd-seed-seeker/releases).

| Asset | Platforms |
| --- | --- |
| `seed-seeker-cli-<tag>-<target>.tar.gz` / `.zip` | CLI for Linux (x86_64, arm64), macOS (Apple Silicon, Intel), and Windows (x86_64, arm64) |
| `seed-seeker-cli-<tag>-<target>-avx2.tar.gz` / `.zip` | CLI built for AVX2 x86-64 machines |
| `seed-seeker-<tag>-<arch>.AppImage` | Native Linux app (x86_64, arm64) |
| `seed-seeker-<tag>-macos-arm64.dmg` | Native macOS app (Apple Silicon, macOS 14+) |
| `seed-seeker-<tag>-ios-arm64.ipa` | Native iPhone and iPad app (iOS/iPadOS 26+, [AltStore Classic / SideStore installation](ios/README.md#installation)) |
| `seed-seeker-<tag>-windows-<arch>.zip` | Native Windows app (x64, ARM64) |
| `seed-seeker-<tag>-windows-x64-avx2.zip` | Windows app built for AVX2 x86-64 machines |
| `seed-seeker-<tag>-android-arm64-v8a.apk` | Android app for ARM64 phones and tablets |
| `seed-seeker-<tag>-android-x86_64.apk` | Android app for x86-64 devices and emulators |

- The Windows app requires the [Windows App SDK 1.8 runtime](https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/downloads).

### CLI
Run **`seed-seeker serve`** locally or over SSH and open a link it prints.
The [web UI](docs/native-host.md) lets that machine search, volunteer, help a
phone or computer, or host helpers on your LAN or Tailnet.

The CLI colors terminal output automatically. Set `NO_COLOR=1` for plain
text. Redirected output, saved reports and JSON exports stay plain.

Build and run benchmark:

```sh
cargo run --release -p shpd-seedfinder-cli -- --benchmark
cargo run --release -p shpd-seedfinder-cli -- -b 1000 --workers 4
```

To search, put the requirements in a JSON file and pass it with `--items` (or `-i`):

```sh
cargo run --release -p shpd-seedfinder-cli -- --items requirements.json
cargo run --release -p shpd-seedfinder-cli -- -i requirements.json -b 1000 --workers 4
```

Searches and benchmarks start at `AAA-AAA-AAA` by default. Add `--random-start` to choose a random starting seed

```sh
seed-seeker --items requirements.json --random-start
```

Searches print one matching seed per line to stdout. Pass `--output FILE` (`-o`) to write to a file, or `--json` to export in the [shared results format](docs/results-export-format.md):

```sh
seed-seeker --items requirements.json --json --output results.json
```

Stage-A GPU preflight acceleration (Metal, Vulkan, or DX12) activates automatically when a hardware GPU is detected and the query uses trinkets, early-deck, floor-feeling, quest, or Vault-24 filters. If the GPU fails, the search warns once and continues on the CPU; `--gpu on` or a named backend makes that an error instead:

```sh
seed-seeker --gpu-info
seed-seeker --items requirements.json --gpu vulkan --gpu-batch 262144
seed-seeker --items requirements.json --no-gpu
```

Scout today's UTC daily run, a date, or a seed (see [docs/daily-runs.md](docs/daily-runs.md)):

```sh
seed-seeker --daily
seed-seeker --daily 2026-09-25
seed-seeker --scout ABC-DEF-GHI
seed-seeker --daily 2026-09-25 --items requirements.json --output daily.txt
```

## Search queries<a id="search-queries"></a>

See [docs/search-query-format.md](docs/search-query-format.md) for the JSON schema and [docs/requirement-editor.md](docs/requirement-editor.md) for the shared requirement editor.

## Benchmarks<a id="benchmarks"></a>

Seeds searched per second, each side at its best:

| Query | Seed Seeker | Java | Seed Seeker / Java |
| --- | ---: | ---: | ---: |
| Four trinkets; grass floor 4; dark garden floor 7 (GPU) | **9,443,685,751** | 508,339 | about 18,600× |
| +5 Crossbow through floor 19 (CPU) | **94,784** | 1,499 | 63.2× |

- **GPU:** RTX 5090 with a Ryzen 9 9950X. Java's rate comes from the CPU machine. With the GPU off, Seed Seeker reaches 1.03 billion seeds/s on that same 16 vCPU EPYC — about 2,020× faster than Java.
- **CPU and Java:** AMD EPYC, 16 vCPUs, Shattered Pixel Dungeon v4.0.4. Java's rate is its fastest 10 seconds once warmed up.

See [GPU benchmark](docs/gpu-benchmark.md) for the method and more machines.

Seed Seeker takes about 15 seconds to measure. The archive holds a prebuilt CLI, so the machine being tested only needs Python 3:

```sh
tooling/benchmarks/pack-quick.sh        # or: pack-quick.sh linux
tar -xzf seed-seeker-bench-*.tar.gz && seed-seeker-bench-*/quick.py  # on the test machine
```

Java needs a few minutes to warm up:

```sh
tooling/java-finder/build.sh
tooling/benchmarks/java_rate.py crossbow
tooling/benchmarks/java_rate.py four-trinkets --jvm large
```

## Development<a id="development"></a>

### Web app

Requires [Bun](https://bun.sh), Rust (`wasm32-unknown-unknown`), and `wasm-pack`:

```sh
bun install
bun run build:wasm
bun run dev:web
```

See [web/README.md](web/README.md), [tooling/web-visual/README.md](tooling/web-visual/README.md), and [tooling/web-deploy/README.md](tooling/web-deploy/README.md) for checks, browser tests, and deployment.

### Android

#### Building

```sh
JAVA_HOME=/path/to/java-21 ./android/gradlew -p android :app:assembleRelease
```

Set `ANDROID_ABIS=arm64-v8a` or `x86_64` to build for a single architecture. See [android/README.md](android/README.md) for setup details.

#### Signing

```sh
"$ANDROID_HOME/build-tools/36.1.0/apksigner" sign \
  --ks "$HOME/.android/debug.keystore" \
  --ks-pass pass:android --key-pass pass:android \
  --out seed-seeker-release-debug-signed.apk \
  android/app/build/outputs/apk/release/app-release-unsigned.apk
```

#### Installing

```sh
"$ANDROID_HOME/platform-tools/adb" devices -l
"$ANDROID_HOME/platform-tools/adb" install -r seed-seeker-release-debug-signed.apk
"$ANDROID_HOME/platform-tools/adb" shell monkey \
  -p dev.seedseeker.unofficial -c android.intent.category.LAUNCHER 1
```

### iOS

```sh
bash scripts/build-ios-app.sh simulator
```

Open `ios/SeedSeeker.xcodeproj` in Xcode. See [ios/README.md](ios/README.md) for signing, installation, and tests.

### macOS

#### Building

```sh
bash scripts/build-macos-native.sh
bash scripts/build-macos-app.sh
```

#### PGO

```sh
rustup component add llvm-tools && bash scripts/record-pgo-profile.sh
```

### Linux

Requires GTK 4.22, libadwaita 1.9, and `glib-compile-resources` (see [linux/README.md](linux/README.md)):

```sh
cargo run -p shpd-seedfinder-gtk
```

AppImage (Fedora 44):

```sh
APPIMAGE_VERSION=dev bash scripts/build-linux-appimage.sh
./dist/seed-seeker-dev-"$(uname -m)".AppImage
```

### Windows

Requires Visual Studio (WinUI + .NET desktop workloads) and the Rust MSVC target (see [windows/README.md](windows/README.md)):

```powershell
.\scripts\build-windows-app.ps1
```

Pass `-Platform ARM64|x64`, `-Configuration Debug`, or `-EngineIsa avx2` as needed.

#### PGO

```sh
PGO_TARGET=x86_64-pc-windows-msvc bash scripts/record-pgo-profile.sh
```

### Testing

#### Rust

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Add `--exclude shpd-seedfinder-gtk` on macOS and Windows.

#### Android

```sh
JAVA_HOME=/path/to/java-21 ./android/gradlew -p android \
  :app:testDebugUnitTest \
  :app:lintDebug \
  :app:assembleRelease
```

#### macOS

For the macOS app, build the Rust static library before running the Swift tests:

```sh
bash scripts/build-macos-native.sh
cd macos/SeedSeeker
swift test
```

## Acknowledgements<a id="acknowledgements"></a>

Seed Seeker reimplements the generation of
[Shattered Pixel Dungeon](https://github.com/00-Evan/shattered-pixel-dungeon) by Evan Debenham.

## License and identity<a id="license-and-identity"></a>

This project is GPL-3.0-or-later.

- Pixel Dungeon © 2012–2015 Oleg Dolya / Watabou
- Shattered Pixel Dungeon © 2014–2026 Evan Debenham

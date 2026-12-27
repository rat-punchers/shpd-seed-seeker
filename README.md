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
  <img alt="Matching seeds per minute on an Apple M4 Pro, 12 workers. +2 Runic Blade (Grim, Corrupting, Vampiric or Crystal) and +2 Ring of Might: Seed Seeker (AutoTrinket on) 94.4, Java 4.5. +5 Crossbow: Seed Seeker (AutoTrinket on) 33,641.8, Java 1,170.5. Both queries through floor 19; separate bar scales. Four trinkets with grass on floor 4 and a dark garden on floor 7: seeds per second on Apple M4 Pro, Seed Seeker 9,747,782, Java 215,455. GPU acceleration, best case on Apple M4 Pro: 364 million seeds per second." src="assets/benchmark.svg">
</p>

<p align="center">
  <i>Matches/minute on an Apple M4 Pro (12 cores). The four-trinket and GPU rows use seeds/second.</i>
</p>

- ⚡️ **21.2–45.2× faster** than Java seed finders on the benchmark queries
- 🚀 **Up to 364 million seeds/second** with [GPU acceleration](docs/gpu-benchmark.md) on an Apple M4 Pro
- 🔍 **Rich queries**: multiple requirements across melee and thrown weapons, armor, wands, and rings
- 🔗 **Share links**: short links to share your search
- 📅 **Daily scouting**: scout today’s UTC daily run, or choose a past or future date
- 🗺️ **Interactive maps**: explore fullscreen floors and the Imp Vault, reveal secrets, and find the Rat King
- 📱 **Native apps**: Material 3, GTK 4 and libadwaita, SwiftUI, WinUI 3

https://github.com/user-attachments/assets/b5baa6be-b305-4d9b-bbdb-bfd1009c187e

https://github.com/user-attachments/assets/7a4dd801-44dc-4ef1-82ce-a7911c46ecad

## Table of contents

1. [Getting started](#getting-started)
1. [Search queries](#search-queries)
1. [Benchmarks](#benchmarks)
1. [Development](#development)
1. [Acknowledgements](#acknowledgements)
1. [License and identity](#license-and-identity)

## Getting started<a id="getting-started"></a>

### Web app

Run searches directly at
[seedseeker.nerdcoder.xyz](https://seedseeker.nerdcoder.xyz/).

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

First two rows: **matching seeds per minute**, through floor 19. +2 Grim/Vampiric/Corrupting/Crystal Runic Blade and +2 Ring of Might.

| Query | Java baseline | AutoTrinket off | AutoTrinket on | AutoTrinket on / Java |
| --- | ---: | ---: | ---: | ---: |
| [+2 Runic Blade and +2 Ring of Might](https://seedseeker.nerdcoder.xyz/#q=QyAhKCsAAeAAAuoKAA) | 4.5 | 65.9 | **94.4** | 21.2× |
| +5 Crossbow | 1,170.5 | 33,756.2 | 33,641.8 | 28.7× |
| [Four trinkets; grass floor 4; dark garden floor 7 (seeds/s)](docs/four-trinket-java-benchmark.md) | 215,454.9 | — | **9,747,781.6** | 45.2× |

AutoTrinket improved match throughput by **43.2%**. These three rows ran on the CPU only.

With GPU acceleration, best case per device:

| Device | Seeds/second |
| --- | ---: |
| Apple M4 Pro | **364 million** |
| GeForce GTX 1660 SUPER | 90.1 million |
| Galaxy S10 | 2.6 million |

The best case is a query the GPU can almost fully screen, such as trinkets, early items and floor feelings. See [GPU benchmark](docs/gpu-benchmark.md) for the queries and the speedup over each device's CPU.

- **Machine for the Java comparison:** Apple M4 Pro (12 cores), macOS arm64, Shattered Pixel Dungeon v4.0.4.

Reproduce the Java comparison:

```sh
tooling/benchmarks/run.sh --minutes 2 --workers 12 --output /tmp/seed-seeker-benchmark
tooling/benchmarks/run-four-trinkets.sh --minutes 2 --workers 12 --output /tmp/seed-seeker-four-trinkets
```

Quick check of Seed Seeker's own speed, CPU and GPU, in about 15 seconds. The archive holds a prebuilt CLI, so the machine being tested only needs Python 3:

```sh
tooling/benchmarks/pack-quick.sh        # or: pack-quick.sh linux
tar -xzf seed-seeker-bench-*.tar.gz && seed-seeker-bench-*/quick.py  # on the test machine
```

## Development<a id="development"></a>

### Web app

Requires [Bun](https://bun.sh), Rust (`wasm32-unknown-unknown`), and `wasm-pack`:

```sh
bun install
bun run build:wasm
bun run dev:web-v2
```

See [web-v2/README.md](web-v2/README.md), [tooling/web-visual/README.md](tooling/web-visual/README.md), and [tooling/web-deploy/README.md](tooling/web-deploy/README.md) for checks, browser tests, and deployment.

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

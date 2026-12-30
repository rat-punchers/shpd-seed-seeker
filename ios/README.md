# Seed Seeker for iOS

Native SwiftUI app targeting iOS 26 on iPhone and iPad. The app uses the same
Rust search, scout, Analyze (`seed_report`), share-link, result-file, seed OCR,
and level-map engine as Android and the web app. The Xcode project compiles the
existing Apple `SeedSeekerKit` sources directly; there is no second
implementation of the wire formats or query models.

See the [iPhone screenshot gallery](../docs/ios/screenshots/README.md) for the
Finder, requirement editors, search results, and Scout workflows.

## Distributed searches

Open **Finder → More options → Environments** to host directly via the embedded
Rust hub or pair with another native app, CLI host, or the optional
[Bun web host](../docs/cluster.md). Grant local network access if prompted; links are never saved.

- **Control** — Finish any local search, then under **Host on this device** check
  the suggested IPv4 address and port (`46003`) and tap **Start hosting**, or paste
  a Bun web host controller link and tap **Connect as controller**. Use
  **Invite helper → Copy helper link** for each trusted device (one-time, 5-minute
  expiry, revocable). Close the sheet and search in Finder: local scanning keeps
  GPU Stage-A screening alongside CPU workers when **Scan on this device** is on
  (idle when off); helpers run CPU workers. Tap Environments to view rates, toggle
  local scans, or edit/forget helpers. Disconnecting or backgrounding cancels the
  search while keeping confirmed results.
- **Help** — Paste a one-time `http://<ip>:<port>/join#join=<token>` link from
  any native app, CLI or web controller, set a name and CPU limit (default 1), and
  tap **Join as a helper**. The screen stays awake; **Stop helping**, closing
  the sheet or backgrounding ends the pairing.

## Scout Analyze beta and screenshots

The **Scout** tab defaults to the Analyze beta UI: it opens a seed (or daily
date) through `seedfinder_seed_report` and shows identities, Catalyst offers and
transmutation order, inline quest cards with the seed's rewards, a floor
descent rail that stays at the top while the header hides on scroll, region floor
banners with alchemy pots, tap-to-inspect item/identity/trinket sheets, query
match highlighting, shared Finder result stepping, open seeds persisted and
switched from the navigation title menu, `/analyze?seed=…` link sharing/opening,
and floor/branch maps (reusing `level_map` with `lorePages`). App settings can turn the beta off
to restore Classic Scout, and includes a link to send Scout beta feedback via a
GitHub issue template.

Seed codes can also be read from a hero-stats screenshot:

- In Scout (beta): the screenshot menu beside the seed field (**Photo Library**, **Files**, or **Paste Image**)
- Shortcuts / App Intent: **Analyze Screenshot**
- Share Sheet: **Analyze in Seed Seeker** (Share Extension
  `dev.seedseeker.ios.share`)
- Files / Open In: PNG and JPEG document types

Screenshot handoffs always open Scout's Analyze UI for that handoff, even when
Classic Scout is preferred; the Classic preference itself is not changed.

The Share Extension prefers the App Group `group.dev.seedseeker.ios` and falls
back to the pasteboard for unsigned sideload builds. The host opens
`seedseeker://analyze-screenshot` and runs the same confirmation sheet as an
in-app open.

Artifact requirements support natural finds or up to ten transmutations, using
the remaining deck at the requirement's floor limit. Scout shows the compact
starting artifact deck, highlights matching targets, and dims artifacts available
in the dungeon. See [artifact search](../docs/artifact-search.md) for the rules.
Tap an item on an inline or expanded map to inspect its original game description,
seeded appearance, upgrades, effects, and container. Map inspection also supports
pointer hover and VoiceOver actions.

## Installation

Seed Seeker requires **iOS 26 or iPadOS 26 or later**. Releases ship an unsigned
ARM64 device IPA (`seed-seeker-<tag>-ios-arm64.ipa`) on
[GitHub Releases](https://github.com/rat-punchers/shpd-seed-seeker/releases)
alongside an AltStore Classic / SideStore source feed. AltStore Classic or
SideStore signs the app with your own Apple Account before installing it.
Opening the IPA directly in Files does not install the app.

Built against the iOS 27 SDK with `IPHONEOS_DEPLOYMENT_TARGET` 26.0. Sideloaded
apps require **Developer Mode** enabled in iOS/iPadOS Settings.

### Set up a sideloading tool

Choose one:

- **AltStore Classic:** follow the [macOS](https://faq.altstore.io/altstore-classic/how-to-install-altstore-macos)
  or [Windows](https://faq.altstore.io/altstore-classic/how-to-install-altstore-windows)
  setup guide. Keep [AltServer](https://faq.altstore.io/altstore-classic/altserver)
  running on your computer, with the device on the same Wi-Fi network or
  connected by USB when installing or refreshing apps.
- **SideStore:** follow its [prerequisites](https://docs.sidestore.io/docs/installation/prerequisites)
  and [installation guide](https://docs.sidestore.io/docs/installation/install).
  Initial setup needs a computer. Afterward, installation and refresh use Wi-Fi
  with LocalDevVPN connected on your device.

Both setup guides cover signing in with your Apple Account, trusting its
developer profile, and enabling Developer Mode in iOS Settings.

### Install via AltStore Classic or SideStore source (recommended)

Adding the source gives you in-app installation and automatic update notices
whenever a new release is tagged:

- **Primary source URL:** `https://seedseeker.nerdcoder.xyz/altstore.json`
- **Fallback source URL (GitHub Releases):** `https://github.com/rat-punchers/shpd-seed-seeker/releases/latest/download/altstore.json`
- **Direct URL schemes (open in Safari on iOS/iPadOS):**
  - AltStore Classic: `altstore://source?url=https%3A%2F%2Fseedseeker.nerdcoder.xyz%2Faltstore.json`
  - SideStore: `sidestore://source?url=https%3A%2F%2Fseedseeker.nerdcoder.xyz%2Faltstore.json`

1. In AltStore Classic or SideStore, open **Sources → +** (or **Browse → Sources → +**)
   and paste the primary source URL, or open the matching `altstore://` /
   `sidestore://` URL scheme in Safari on your device.
2. Open the **Seed Seeker** source and tap **Free** (or **Get**) to download,
   sign, and install the latest release.
3. If prompted about app extensions, choose **Keep App Extensions** to enable
   the **Analyze in Seed Seeker** Share Sheet extension (uses 2 of your 10 weekly
   free-account App IDs), or **Remove App Extensions** to use 1 App ID (Photo
   Library, Files, Paste Image, and Shortcuts still work).

### Install manually from an IPA

1. Download `seed-seeker-<tag>-ios-arm64.ipa` from
   [GitHub Releases](https://github.com/rat-punchers/shpd-seed-seeker/releases)
   and save it to Files on your iPhone or iPad.
2. Open AltStore Classic or SideStore and go to **My Apps**.
3. Tap **+**, select the downloaded IPA, and wait for signing and installation
   to finish.
4. Open **Seed Seeker** from the Home Screen or App Library.

### Refresh and update

With a free Apple Account, sideloaded apps expire after **7 days**. Refresh
both Seed Seeker and your sideloading tool before their timers expire. In
AltStore Classic, use **Refresh All** while AltServer is reachable. In
SideStore, tap the remaining-days counter in **My Apps** while connected to
Wi-Fi and LocalDevVPN. Background refresh can help, but check the expiry timers
yourself. See [AltStore's refresh guide](https://faq.altstore.io/altstore-classic/your-altstore)
and [SideStore's refresh steps](https://docs.sidestore.io/docs/installation/install).

If you installed from the AltStore/SideStore source, updates appear in the
**My Apps** tab automatically. If you installed manually, download the newer
release IPA and import it through **My Apps → +** again. Keep the existing app
installed and use the same sideloading tool and Apple Account to preserve local
data. Deleting the app removes its local data.

Free accounts normally allow three active sideloaded apps (including AltStore
or SideStore) and ten active App IDs per seven-day window. See
[SideStore's account limits](https://docs.sidestore.io/docs/faq#what-limitations-does-sidestore-have)
for details.

## Build requirements

- Xcode 27 with the iOS 27 SDK
- An Apple Silicon Mac
- Rust with both Apple mobile targets:

  ```sh
  rustup target add aarch64-apple-ios-sim aarch64-apple-ios
  ```

## Simulator build

From the repository root:

```sh
bash scripts/build-ios-app.sh simulator
```

This builds the real Rust engine with release optimizations, LTO, and the same
allocator as the other native frontends. It then builds the SwiftUI app for an
arm64 iOS simulator and writes `dist/ios/simulator/Seed Seeker.app`.

Open `ios/SeedSeeker.xcodeproj`, select the **SeedSeeker** scheme and an iOS 26
or later simulator such as **iPhone 18 Pro**, then Run. Building directly from
Xcode also builds the Rust archive and bundles the shared artwork automatically.

## Device build

```sh
bash scripts/build-ios-app.sh device
```

The unsigned device bundle is written to `dist/ios/device/Seed Seeker.app`.
For a signed build, select a development team in Xcode or supply it to the script:

```sh
IOS_DEVELOPMENT_TEAM=YOUR_TEAM_ID bash scripts/build-ios-app.sh device -allowProvisioningUpdates
```

Use `-derivedDataPath target/ios/device-build` to build a device app alongside
simulator tests without sharing Xcode's build database. The script also accepts
`-configuration Debug`; the Rust engine retains release optimizations.

### Package an IPA

From the repository root:

```sh
bash scripts/build-ios-app.sh device CODE_SIGNING_ALLOWED=NO
bash scripts/package-ios-ipa.sh
```

The packaging script reads `dist/ios/device/Seed Seeker.app` and writes
`dist/ios/SeedSeeker.ipa`. It rejects simulator and signed bundles. Pass an
output path as its first argument to choose a different filename:

```sh
bash scripts/package-ios-ipa.sh dist/ios/seed-seeker-dev-ios-arm64.ipa
```

The [release workflow](../.github/workflows/release.yml) builds this device IPA,
publishes `seed-seeker-<tag>-ios-arm64.ipa` on GitHub Releases, and generates
`altstore.json` from `ios/altstore/source-template.json` and the packaged IPA's
`Info.plist`. `altstore.json` is published to both
`https://seedseeker.nerdcoder.xyz/altstore.json` (primary) and the GitHub
Release (`releases/latest/download/altstore.json`, fallback). The website
deploys before the native builds finish and keeps the previous `altstore.json`
until the release is published. Before tagging
`vX.Y.Z`, bump both `MARKETING_VERSION` (to `X.Y.Z`) and
`CURRENT_PROJECT_VERSION` in `ios/SeedSeeker.xcodeproj/project.pbxproj` so
AltStore Classic and SideStore detect the update. A manual workflow run builds
downloadable Actions artifacts without publishing a GitHub release. CI needs no
Apple signing certificate, provisioning profile, or signing secrets; users sign
the IPA with their own accounts when installing it. The IPA is included in the
release's `SHA256SUMS.txt` alongside the other assets.

### Device behavior

The bundle identifier is `dev.seedseeker.ios`. A device must run iOS 26 or later.
The app registers `seedseeker://` query links, JSON result documents, and image
document types for screenshot Open In. The Share Extension bundle is
`dev.seedseeker.ios.share`. Local searches use iOS continued-processing
tasks in the background when the system permits them.

Background processing support can also depend on the sideloading tool's handling
of the app's background-task registration. When continued processing is
unavailable (including Simulator), the app saves
a drained native search checkpoint before suspension and resumes on return.
An explicit Cancel remains cancelled. Drafts, presets, retained seed recipes,
and completed results also survive relaunches. The compact-chip and worker
preferences stay on the device and are excluded from shared queries.

**GPU acceleration**, in Search settings under Performance, is on by default and
can be changed during a search. iOS does not allow GPU work in the background,
so the app stops it synchronously on the way out (`BackgroundSearch`), and a
search that continues there uses the CPU. The saved setting returns with the app.
The Simulator always reports that it has no supported graphics chip: its Metal
aborts the process when the engine opens a device. Test the GPU itself on a
device.

Android's battery-optimization opt-out and APK downloader are platform-specific:
iOS uses continued processing and the chosen signing/distribution channel.
The HTTPS query-link codec is shared with every other frontend; automatic
universal-link routing would additionally require a signed Associated Domains
entitlement and a hosted Apple association file for that signing team. The
registered `seedseeker://q/CODE` form works in local simulator builds.

## Tests

The [CI workflow](../.github/workflows/ci.yml) builds the unsigned ARM64 device
app and packages and validates its IPA on every pull request and push to `main`.
The `iOS` job uses Xcode 27 and needs no signing secrets. Its `ios-ipa` artifact
contains `SeedSeeker.ipa` and is retained for seven days.

The iOS test target runs the shared Apple engine/model tests and iOS map interaction
tests inside the app so catalog and sprite resources resolve from the real bundle:

```sh
xcodebuild -project ios/SeedSeeker.xcodeproj -scheme SeedSeeker \
  -destination 'platform=iOS Simulator,name=iPhone 18 Pro' \
  -derivedDataPath target/ios/build CODE_SIGNING_ALLOWED=NO test
```

Rust is always built in release mode, including when the Swift configuration is
Debug. Shared randomized test samples retain the repository's CI test budget.

## Project layout

- `SeedSeeker/`: iOS SwiftUI interface and platform integrations (including the
  Scout Analyze beta, App Intent, and screenshot inbox). Xcode uses a synchronized
  source group, so new Swift files are included automatically.
- `SeedSeekerShare/`: Share Extension that hands screenshots to Scout Analyze.
- `SeedSeekerTests/`: iOS viewport and map inspection regressions, run alongside
  the shared `SeedSeekerKitTests` sources.
- `../macos/SeedSeeker/Sources/SeedSeekerKit/`: shared models, persistence, codecs,
  engine bridge, search controller, and map scene decoder; built as a static
  framework within the iOS project.
- `CSeedFinder/module.modulemap`: exposes the existing shared C ABI header.
- `../scripts/build-ios-native.sh`: builds the target-specific Rust static
  archive in `target/aarch64-apple-ios[-sim]/release/` and generates the engine
  revision header under `target/ios/generated/`.
- `Assets.xcassets/`: app icon and About preview rendered from the existing
  `assets/icon/seed-seeker-square.svg`. `scripts/generate-icons.sh` regenerates
  them alongside the other platform icons.

The project bundles the canonical Android catalog, item atlases, metadata, and
Shattered Pixel Dungeon license from
`android/app/src/main/assets/third_party/shattered-pixel-dungeon/`. Dungeon icons
come from the web frontend's shared assets. Both artwork attributions and the
full license ship in the application bundle. No Sparkle framework is included.

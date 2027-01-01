# Seed Seeker for iOS

Native SwiftUI app targeting iOS 26 on iPhone and iPad. The app uses the same
Rust search, scout, Analyze (`seed_report`), share-link, result-file, seed OCR,
and level-map engine as Android and the web app. The Xcode project compiles the
existing Apple `SeedSeekerKit` sources directly; there is no second
implementation of the wire formats or query models.

See the [iPhone screenshot gallery](../docs/ios/screenshots/README.md) for the
Finder, requirement editors, search results, and Scout workflows.

## Finder

The interface follows system appearance, text size and accessibility settings.
Edit a requirement or add another. Drag one item onto another to match either.
Use the floor slider or the region menu for an exact limit. The numbered
shortcuts select the last ordinary floor of each region. Tap **Quests & rooms**,
**Challenges** or **Performance** to open the related search settings.
On a wide iPad, Finder shows requirements and results side by side.

## Distributed searches

Open **Finder → More options → Environments** or tap **Environments** in Community.
Grant local network access if prompted.

- **Control** — Finish active searches. Start hosting on your LAN or tailnet (default
  `0.0.0.0:46003`, private IPv4 only) or paste a private [web host](../docs/cluster.md)
  controller link and confirm the host. Start the search in Finder. You can check rates,
  configure helpers and toggle local CPU/GPU scans in Environments. Disconnecting or
  backgrounding cancels the search and keeps confirmed results.
- **Help** — Tap **Find nearby hosts**, enter a private IPv4 address with optional port
  or HTTPS host, paste a helper link, or scan an invite using the camera or Photos.
  Check the host, device name and CPU limit before joining. The host sees your IP and
  device name. Closing the sheet keeps helping. The screen stays awake until you
  stop helping or put the app in the background.
- **Community** — **Browse searches** loads the public lobby and refreshes it every
  15 seconds while open. Review a host before joining. Private invites and Environments
  work without loading the lobby. The review shows only the origin and clears on loss of focus.
- **Share & transfer** in Finder shows the current board and the original query for saved
  matches. Export packages matches with their original query through the iOS document picker.

## Scout Analyze beta and screenshots

**Analyze** generates a seed report for a code or daily date. Search identities by name,
color, rune or gem. Tap a match to jump to its floor, inspect quest rewards, compare
Catalyst offers or browse transmutations. Use the title menu to switch saved seeds.
Tap **Jump to** on a map to move between floors and branches, or fit the map to
restore its original zoom. Share a report with a `/analyze?seed=…` link. App settings
include beta feedback and a switch back to Classic Scout.

Read a hero stats screenshot using Analyze’s photo, file or paste menu, the **Analyze
Screenshot** shortcut, **Analyze in Seed Seeker** in the Share sheet, or Open In from Files.
A screenshot opens Analyze even when Classic Scout is preferred and leaves that preference intact.

The Share extension prefers the App Group `group.dev.seedseeker.ios`. When the shared
container is unavailable, copying requires consent and replaces the clipboard with a
device-only image that expires after two minutes. An inbox handoff never reads the clipboard.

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
Xcode also builds the Rust archive and bundles the catalog and item atlases.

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
- `Assets.xcassets/` contains the app icon from `assets/icon/seed-seeker-square.svg`.

The project bundles the canonical Android catalog, item atlases, metadata, and
Shattered Pixel Dungeon license from
`android/app/src/main/assets/third_party/shattered-pixel-dungeon/`. Both artwork attributions and the
full license ship in the application bundle. No Sparkle framework is included.

# Seed Seeker Android

Seed Seeker is an independent, unofficial seed-search interface for Shattered Pixel Dungeon. It uses an original Jetpack Compose UI and does not include or reuse the game's UI components.

The debug build deliberately uses `DemoNativeSeedFinder` as its search engine, so UI states can be exercised with deterministic sample seeds. Interactive scouting uses the real engine in all build types, including trinket effects and match highlights. Release and dev builds select `JniNativeSeedFinder`, whose compact wire contract is documented in `NativeSeedFinder.kt`. All build types package `libshpd_seedfinder.so` for the selected ABIs (built through `scripts/build-android-native.sh`): wire codecs such as the share-link format always run the canonical Rust implementation through `dev.seedseeker.app.engine.JniBindings`, even in debug APKs.

Build with:

```shell
./gradlew :app:assembleDebug
./gradlew :app:assembleDev
./gradlew :app:assembleRelease
```

`assembleDev` builds the real engine with release optimizations, but uses the
application ID `dev.seedseeker.unofficial.dev` and launcher name **Seed Seeker
Canary** so it can be installed alongside the production app. Its yellow icon
distinguishes it from production's blue icon. It is signed with the standard
local Android debug key and has the version-name suffix `-dev`.

Release CI publishes separate `android-arm64-v8a.apk` and `android-x86_64.apk`
downloads. Local builds include both ABIs by default; set `ANDROID_ABIS=arm64-v8a`
or `ANDROID_ABIS=x86_64` to select one. This filters both the Rust engine and
transitive AndroidX native libraries. Native libraries remain uncompressed in
the APK so Android can load them without extracting another copy at install time.

The Canary APK is written to `app/build/outputs/apk/dev/app-dev.apk`. Keep the same
local debug keystore (`~/.android/debug.keystore`) when building updates for an
existing Canary installation. Canary has its own app data, separate from
production and the debug demo.

The build uses Gradle 9.4 and AGP 9.1. Run Gradle on JDK 21 with Android SDK 36
and NDK `28.2.13676358` installed; app bytecode remains Java 11 compatible. The
native build also needs these Rust targets:

```shell
rustup target add aarch64-linux-android x86_64-linux-android
```

If a newer JDK is your shell default, set `JAVA_HOME` to JDK 21 before invoking
the wrapper. `ANDROID_HOME` or `android/local.properties` must identify the SDK.

The app targets API 36, supports API 23+, keeps the original dark slate, Shattered green and yellow theme in both system modes, opts into edge-to-edge drawing, and uses AndroidX's predictive-back handler for in-app navigation. It uses Internet access for update checks and cluster connections, foreground-service and wake-lock permissions for local background searches and background cluster helping, and requests notification permission on Android 13+ when the first search or helper session starts. Declining notification permission still allows searching and helping. Android lists active services in its active-apps controls.

## Environments

Host directly via the embedded Rust hub or join another native app, CLI host, or the optional [Bun web host](../docs/cluster.md) on a trusted LAN or tailnet. In **Finder → More options → Environments** or **Community → Environments**, choose one role. External controller `/#host=` links are read from the clipboard only on a tap and never saved.

**Control** — Stop any local search first. Under **Host on this device**, **Start hosting** defaults to `0.0.0.0` (port `46003`) so helpers on your LAN and tailnet can discover this device automatically, or open **Network settings** to override the bind address and port. Binding to a loopback address (127.0.0.0/8) restricts connections to this device and turns discovery off. You can also **Paste controller link** from an external Bun web host and tap **Connect** (anyone with that `/#host=` link can replace the controller). While active, copy the non-secret host address from **Helpers** if a helper needs to connect manually.

Choose **Back to Finder** and start or resume **Search** as usual. Canary and release preserve local GPU Stage-A screening alongside CPU workers when **This device** is enabled (leaving the local GPU idle when **This device** is off), while helpers run CPU workers. The debug demo keeps sample searches local. Tap **Environments** above the search controls to see rates, tested seeds and matches, switch off **This device**, pause a helper, or edit/forget helpers (including offline ones).

**Help** — Open **Help** to scan for nearby controllers on your LAN automatically, tap **Refresh** to re-scan, and tap **Join** on a compatible host—or enter a LAN/tailnet IP (`192.168.1.20:46003` or `100.x.y.z:46003`; Android does not enumerate tailnet peers automatically) or HTTPS origin in **Host address**, set a device name and CPU worker limit, and tap **Join as helper**. Helping belongs to the application and runs under a `specialUse` foreground service (`HelperService`) with a partial CPU wake lock (and a high-performance Wi-Fi lock on Android < 14; on Android 14+, exempting the app in battery settings is recommended) plus an ongoing **Cluster helper** notification with a **Stop** action. The screen does not need to stay awake: closing the sheet, switching apps, removing Seed Seeker from recents, or locking the phone keeps helping—and keeps reconnecting across temporary drops—until you tap **Stop helping**, tap **Stop** in the notification, or the controller removes the helper or restarts its session. Unexpected stops post a dismissible **Helping stopped** notification. Stop helping before starting a local search.

**Community** lists public searches. Pull down to refresh and use **Searching now** to filter out waiting rooms. Tap the worker count (or **Helper settings** on small screens) to set your device name and CPU limit. Tap **Paste link** or **Scan QR** to review an invitation before connecting. The scanner accepts a camera image or a saved screenshot.

**Control** keeps the screen awake and survives rotation, while locking the phone, backgrounding the app, or exiting disconnects the controller and stops a distributed search (Finder keeps the results and can resume later). Standalone searches and cluster helping both continue in the background.

## Navigation, motion and screenshots

Finder opens on the requirement board for a fresh search. Use the **Max floor** slider under **Search settings → Dungeon** to set the search limit. The settings row shows the saved limit when you return. In **Add requirement**, use **Find an item** across categories. Use **Presets** in the toolbar (the star on narrow screens) to search by name or item and preview a query before applying it. Confirm **Clear results** to remove all saved seeds, including hidden matches.

Scroll through Scout to see loot by floor. Tap a floor heading to open its map. Returning to Finder keeps your position in the list of results.

Wider windows use a navigation rail. When the remaining space fits two panes, Finder shows the board and results side by side. On phones, tap either collapsed heading to switch views.

The Material 3 Expressive motion helpers in `ui/Expressive.kt` run during drawing so layouts measure the same with or without motion. Looping effects stop when you enable **Remove animations** in Android accessibility settings.

To render the app and individual screens to `app/build/outputs/showcase/` without a device, run

```shell
SEEDSEEKER_SHOWCASE=1 ./gradlew :app:testDebugUnitTest --tests '*AdaptiveFinderTest*' --tests '*ExpressiveShowcaseTest*' --tests '*NativeSurfacesTest*'
```

## Background searches and recovery

**Search** checks the saved pool, then looks for more toward 1,024 unique results. All
loaded and discovered seeds stay in the pool until **Clear results**. Imports
add to it. Query changes and non-matches never discard seeds, so any later
search can bring hidden matches back.

In **App settings**, check battery limits and search notifications.
In the Finder's **More options** menu, **Import results…** opens a JSON file and
**Import from clipboard** reads copied JSON in the same results-export format.
Both restore the saved query and add its seeds to the pool, using the same
validation, deduplication, and import limits. Stop any running search before importing.
**Copy search** puts the current query on the clipboard as JSON; importing that
text loads the query alone, like opening a shared link.

An unchanged query resumes its previous scan; an edited query starts a fresh
traversal after checking the full pool. Each saved seed retains its source
query and original recipe, allowing a previously unnecessary automatic
trinket to be reapplied before testing. There is no separate filter action or
related/unrelated classification.

Local searches belong to the application and run under a foreground service, so switching apps, recreating the activity, removing its recent-apps task, or locking the screen does not cancel the native engine. The ongoing **Seed searches** notification opens the app and provides a **Stop** action. A partial CPU wake lock is held only while the service is running and released when the search finishes, stops, or is interrupted.

Android's deep Doze mode and manufacturer battery restrictions can still suspend background searches and cluster helping. **Settings → Background search → Battery settings** opens Android's battery controls. Exempt Seed Seeker from optimization for uninterrupted locked-screen searching and helping. This increases battery use. The app does not request an exemption automatically. See Android's [Doze documentation](https://developer.android.com/training/monitoring-device-state/doze-standby).

Every 15 seconds, a local search cooperatively stops the native workers, drains all matches, atomically saves the exact remaining traversal and full result collection, then resumes. The engine's running cursor is never used as a checkpoint. Queries, trinket recipes, worker count, Target and detached/refine history survive process death. A kill may replay work since the last checkpoint. Overlapping results are deduplicated. A kill before the first checkpoint restarts the fresh traversal or filter. Completed and explicitly stopped searches stay stopped when restored.

Distributed searches save verified recipes every 15 seconds without interrupting helper assignments. After process death, reconnect and tap **Search** to replay from the last fully drained window or start a fresh traversal.

Android may restart an interrupted local service. If it does not, reopening the app resumes the saved search. Force-stop and reboot require reopening the app. Recovery files are private and excluded from backup. An app/engine version change restores results but discards old traversal coverage so searches cannot silently mix engine versions. The foreground service uses `specialUse` for user-initiated offline computation. Its use case is declared in the manifest.

To verify local searches, use the real-engine Canary build.

1. Start a long search, wait at least 20 seconds, then lock the phone. Unlock and
   verify progress increased; repeat with battery optimization disabled for a Doze test.
2. Rotate the phone, switch apps, and remove Seed Seeker from recents. Reopen from
   the notification and verify the query/results and active search are retained.
3. Use `adb shell am force-stop dev.seedseeker.unofficial.dev`, reopen, and verify
   the search resumes with saved results. Repeat during refinement and after a reboot.
4. Stop through the notification, reopen, and verify no search restarts. Repeat
   after pressing Clear, and with notification permission denied.

## GPU acceleration

**Search settings → Performance → GPU acceleration** lets the engine rule out
seeds on the GPU for standalone searches and for local scanning as a cluster controller (staying idle when **This device** is off in Environments); CPU workers still check every seed it keeps, so results never
depend on it. The switch is on by default, applies at once even during a
search, and is stored on the device beside the worker count. Neither it nor any
GPU state enters queries, presets, share links, results files or checkpoints.
A GPU problem never fails a search, which carries on with the CPU.

`SeedSeekerApplication` hands the engine the saved choice and a private
directory for its crash marker before anything can resume a search. The GPU
itself is first touched when a search starts or the settings open, always off
the main thread. `GpuController` holds the state, `GpuText.kt` all wording.
The JNI contract is documented in `NativeSeedFinder.kt`.

Debug builds pretend to have a GPU that speeds up every search.
`GpuLiveUiTest` and `SearchSettingsUiTest` render the states to
`app/build/outputs/gpu-ui/` and `app/build/outputs/search-settings-ui/`.

## Licensing

This project is licensed under GPL-3.0-or-later. The unmodified `items.png` atlas is redistributed from Shattered Pixel Dungeon v4.0.4 under that license; details and integrity metadata live under `app/src/main/assets/third_party/shattered-pixel-dungeon/`.

Shattered Pixel Dungeon is copyright © 2014–2026 Evan Debenham. Pixel Dungeon is copyright © 2012–2015 Oleg Dolya. Seed Seeker is not affiliated with or endorsed by Shattered Pixel Dungeon or its authors.

## Scout scrolling

The seed form scrolls out beneath the app bar. The item and floor counts share
a caption. At larger font sizes, the requirement count moves below it. As you
scroll, the caption fades and the seed scales to fit beside the copy and info
actions. The compact badge shows a check for a complete match or the current
count for a partial match. Four trinket icons appear on the right when the catalyst scrolls
out of view. Tap the strip to expand the choices. Scrolling back to the top reverses the transition.

`./gradlew :app:testDebugUnitTest :app:lintDebug` runs the Android checks without
an emulator. The Scout Compose tests use Robolectric's native renderer and save
review screenshots under `app/build/outputs/scout-ui/`.

## Search drafts

The Finder automatically saves the current query, including requirements, floor
limits, quest filters, challenges, and trinket options, and restores it on the
next launch. Empty drafts are saved too. Fireblast +3 is only the default when
there is no readable saved draft. Named presets remain separate; search results
and running searches are not restored.

## Requirement details

After choosing an item, tap **Next**. Search results open the details directly.
The preview shows the item and its current Finder badges. Choose **Exactly** or
**At least**, then tap or drag the slider. Its handle shows the current upgrade
and snaps to levels available for that item and mode. **Any** hides the slider.
Use **Total item count** separately to change the number of copies.
Tap **Source** to pick a location or reward. Use the back arrow to change the
item or the close button to discard the draft. Only **Add** or **Save** applies
the changes.

## Trinkets

The requirement picker has a named Trinket category, including either/or groups.
Trinkets use a second details page for the matching-trinket switch and the
shared save and trash controls, without equipment filters. Scout shows
four square choices beneath the catalyst on its actual floor, highlights matching
choices with a flat green fill, and shows the remaining trinkets in
transmutation order. The icons wrap when space is tight. TalkBack announces
the position, name and match status of each trinket. Sprite drawing uses nearest-neighbor filtering.

**Allow transmutations** adds an **At most N** limit from 1–13, including the
initial offers. Drafts, presets, exports and share links retain the limit.
Probability estimates and AutoTrinket use the shared engine policy. AutoTrinket
still retains a helper only when the other requirements need it.

With transmutations disabled, the requirement editor can choose matching trinkets at +3. The engine applies
that selection after the first brewing opportunity, with ambiguous offered OR
alternatives leaving no trinket selected. Presets, exports, and share links keep
this choice. Probability estimates use the selected generation effects.

Tap any of the four offered scout cards to apply it, or tap the selected card
again to deselect it. The selected card carries an “Applied +3” badge. Each
rescout keeps the query and explicit override together so match highlights use
the same generated world.

Scout requests use SSQ5 (little-endian challenge mask and length-prefixed seed
and override, followed by canonical query JSON). SSC8 responses include floor room summaries after the SSC7 item mappings.
SSC7 extends SSC6 with all 36 [item mappings](../docs/item-mappings.md). The info button beside
the scouted seed opens potion, scroll, and ring grids with up to six columns
per category, in game class order. The seed's actual appearance is
centered in each tile, with its identity glyph at the top right, using the game's
journal frame geometry. Tap a tile to reveal and copy its identity. Screen
readers announce the same description. The dialog scrolls independently of the
Scout floors. Older packets omit this button.

SSC6 responses extend SSC5
with a UTF-8 selected ID and big-endian unsigned 16-bit length; an empty ID means
no selection. The decoder also accepts SSC3, SSC4, SSC5, and SSC6.

SSC5 contains the SSC3 layout followed by a 17-entry trinket deck: a one-byte
count and UTF-8 IDs with unsigned 16-bit lengths. After the deck, SSC5 carries a one-byte
feeling count (0..20), followed by depth/feeling byte pairs in strictly ascending
regular-floor order (1..24, excluding boss floors). Feeling IDs are none=0,
chasm=1, water=2, grass=3, dark=4, large=5, traps=6, secrets=7.
The deck ordering is independent of item sorting. Scout floor headings show an icon with an accessible label for unusual floor
conditions. Normal floors omit the icon.

## Floor maps and reward choices

Tap a supported Scout floor heading to open its map above the loot, or tap again
to close it. Maps start closed, with one floor open at a time; empty floors and
boss floors 5 and 15 are included. Tap **Expand map** for a full-screen Material dialog. Pinch
or double-tap to zoom, and drag to pan; double-tap again to return to fit zoom.
The rounded previous/next control at the bottom and horizontal swipes at fit zoom
browse floors. Tap the trinket icons to
see all four offers by name. Choose **No trinket** to clear the selection. Changing
trinkets keeps the floor, zoom, pan and available quest area. Inline and expanded
maps keep independent viewports. **Mine** and **Vault** open the quest areas.
The Vault selector replaces the matching heading label. **Secrets** switches the
concealed/revealed scene without generating another map.

Map requests use the completed scout's challenges and resolved trinket. JNI map
generation and PNG decoding run off the UI thread, with bounded document and
atlas caches. The native Canvas renderer implements the engine's version 3
[sprite scene](../docs/level-map-format.md), including initial items, containers,
actors, sprite animations, item glows, continuous particles, seeded Vault hazards,
additive blending, wall/darkness masks and chasm clipping. It redraws only changed
scenery tiles, renders particles at the display rate, stops animation while hidden,
and uses time zero when Android's animator duration scale is disabled. The embedded
map artwork's [attribution](../crates/seedfinder-core/assets/level-map/ATTRIBUTION.md)
is separate from the older item-picker atlas.

Mutually exclusive rewards carry compact lettered choice chips with accessible
option descriptions. When the engine marks a reward as a requirement match,
conflicting alternatives in that group dim; compatible options and unrelated
groups retain their normal appearance. Requirement effect-count badges use a
stationary ring with evenly spaced, smoothly blended effect colors.

`LevelMapTest` exercises the real host JNI, generates map review images under
`app/build/outputs/level-maps/`, and checks particle scheduling, glows, secret
stacks, additive blending and occlusion. `ScoutChoicesTest` covers choice conflicts
and supported empty/boss-floor navigation.

## Matching extra wand copies

Add **Wand of Disintegration** at +4 with a count of 3. Add **Any wand**
as a separate ordinary requirement. Choose **At least** and set the
upgrade to +1. Turn on **Allow matching extra copies** and save. The chip
shows **Copies OK**. Tap **Wand rules** to show or hide the explanations
for extra copies and Auto resin.

Either extra Disintegration wand can satisfy the +1 requirement. If both
are +0, the search requires another qualifying wand. The main +4 wand
cannot fill that slot. The switch is off by default and appears on
single wand requirements outside stacks, either/or groups and blankets.

## Blanket requirements

The collapsed **Blanket requirements** section adds conditions on items already
chosen to fulfill ordinary requirements or supply Arcane Resin. Expand it to
add or edit filters, including either/or alternatives. Each blanket applies all
its filters to one chosen item; separate blankets may use the same or different chosen items.
Blankets do not request extra copies, combined levels, or trinket selection.
At least one ordinary requirement is required to search. Saved queries, results
files, and version 9 share links preserve blankets.

## Arcane Resin

Choose **Arcane Resin** when adding a Wand requirement. Set a minimum amount or
choose **Auto** to find enough resin to upgrade each kept wand to +3.
In **Amount**, tap a resin shortcut or enter a whole number from 1 to 65,535.
The preview updates as you change the amount, donor filters and Mage credit.
Tap **Wand rules** for details about the Mage’s starting wand. **Add** or
**Save** applies the condition.
Extra stack copies are reserved for Blacksmith reforging: they need no resin
upgrades and cannot also be consumed as resin donors.
Auto counts each kept wand once. In a wand’s editor, **Exclude from Auto resin**
keeps it reserved without budgeting resin upgrades; the board marks it **No resin**.
Extra copies are excluded automatically. The per-wand option is useful for a wand
you intend to imbue, because resin upgrades do not transfer to the staff. Donor wands are consumed for resin, including
those witnessing blankets, and add no upgrade cost. Wands already at +3 or higher
need no resin. The requirement chip shows **Auto**.
Optionally limit donor wands by curse status, floor, or source. Donors must
be uncursed by default. Each surplus wand contributes `2 × (upgrade + 1)` resin;
wands reserved for ordinary requirements cannot also become resin. Resin is one
separate requirement and can be searched on its own.

**Include Mage’s starting wand** adds a one-time **2 resin** credit in either mode.
Enable it when planning to recover the starting Magic Missile wand with Wand
Preservation and dismantle it after imbuing. The recovered wand is always +0:
imbuing a +1, +2, or +3 wand does not change its resin yield. The credit is a
player assumption, independent of the generated donors’ source and floor filters;
it does not add a generated wand or satisfy an item/blanket requirement. Staff
upgrade planning and talent availability are not inferred by the search.

The requirement can be edited or removed from the board. Saved drafts, presets,
share links, result exports, and search refinement retain its mode, amount, and filters.
Auto uses version 10 share links; the starting-wand credit and exclusions use
version 12, including any floor requirements. Version 11 floor-filter links
retain their encodings.
Scout highlights the contributing wands, and the engine supplies the match estimate.

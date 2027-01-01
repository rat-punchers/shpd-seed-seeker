# Seed Seeker for Windows

The Windows client is a native WinUI 3 desktop app using Fluent Design 2 and the same Rust engine and wire formats as the macOS and Android clients.

## Requirements

- Windows 10 1809 or newer (Windows 11 recommended)
- Visual Studio with **WinUI application development**, **.NET desktop development**, and ARM64 tools
- Rust MSVC ARM64 target: `rustup target add aarch64-pc-windows-msvc`

Open `SeedSeeker.slnx` in Visual Studio and select ARM64, or run `.\scripts\build-windows-app.ps1` from the repository root.

The app is unpackaged and framework-dependent. The Windows App SDK 1.8 runtime must be installed; Visual Studio installs it on development machines.

On first launch the app registers the `seedseeker://` link scheme for the current user (per-user `HKCU` entries, refreshed on every launch), so shared query links open in the app — in the already-running instance when there is one.

## Finder

Snap the window next to the game. At full width, Query, Results and Scout
are side by side. Smaller windows show the results beside the query or the
scouted seed. In a narrow window, use the pane tabs. Starting a search
opens Results and a cancel button stays available while viewing Scout.

Pick a starter card to load a preset and review its requirements before
starting a search. Once matches arrive, press **Ctrl+F** and type part of a
seed (with or without hyphens), a trinket name or a result number like
**#12**. **Enter** scouts the first match. **Esc** clears the filter.
J/K and the arrow buttons step through the filtered list. Export and
refinement still use the whole result set.

Press **Ctrl+L** to enter a seed or daily date. Scout’s clock menu keeps the
last ten successfully scouted codes and dates until you clear the menu or
close the app. Reopening a code scouts it again.

The **Shortcuts** button in the status bar lists Finder commands, including
**Ctrl+1/2/3** for pane focus, **Ctrl+N** to add a requirement, **Ctrl+O**
to open a file and **Ctrl+Enter** to start or cancel a search.

Type an item name in the requirement editor to search across categories.
Use Down and Enter to choose a suggestion, then review the live preview
before adding it. Under **Search scope**, open the floor range to choose
an exact limit by region. **Performance** includes **Half** and **All**
presets for local workers.

After scouting, press **Ctrl+G** or choose **Floors** to jump to a floor.
Search by floor number, region, quest, source or item. For example,
**Caves ring** lists floors in the Caves with rings. Enable **Matched items**
to restrict the results to item rows marked by the search. Enter jumps to
the first visible floor.

## Community

Use **F5** to refresh the public lobby. Search by title or use **Searching now**
to hide idle searches. Set the worker limit before joining. A private link
goes in the masked join field. Enter submits a valid link. While helping,
the status card shows worker activity and progress. **Stop helping** frees
the local workers.

## Environments

Open **Environments** beside **Query** and choose **Host**, **Connect** or **Help**.
Host directly on a trusted LAN or tailnet, or connect to an optional
[Bun web host](../docs/cluster.md) for browser helpers. HTTP is unencrypted.
The app masks pasted links, shows the destination and never saves credentials.
Disconnect or stop helping before switching roles.

### Control searches

1. Finish or cancel any local search first. For native helpers (desktop apps,
   phones, or `seed-seeker --cluster-worker`), leave **Bind IPv4** as `0.0.0.0`
   (or blank) and port `46003` and click **Start hosting** — no Bun, WASM build,
   or `#host=` link copy-paste is needed. The embedded Rust hub broadcasts on
   your LAN and Tailnet, accepts only private IPv4 peers, and keeps the
   controller credential in memory. Binding to 127.0.0.1 restricts connections
   to this PC. Alternatively, use **Connect** to paste the private controller
   link (`/#host=`) printed by an external Bun web host, check the origin and
   choose **Connect as controller** (taking control from any previous controller).
2. Helpers on your LAN or Tailnet can discover this PC automatically under
   **Nearby controllers**, or join directly with the displayed address
   (**Copy address**).
3. Choose **Back to search** and use **Start Search** as usual. When **Scan on
   this PC** is enabled, local scanning preserves local GPU Stage-A screening
   (using **Performance → GPU acceleration**) alongside local CPU workers from
   **Performance → Workers**; helpers run CPU workers. Each search keeps its
   original mode, including while checking saved results and requesting more
   matches. **Cancel Search** works throughout these steps.
4. Select the cluster status above the search button to reopen Environments.
   Check each device’s rate, seeds tested and matches. **Edit** lets you
   rename, enable or disable a helper and adjust workers up to its CPU limit,
   even when it is offline. **Forget** removes it from the cluster.
5. Turn off **Scan on this PC** to leave scanning to helpers and keep the local
   GPU completely idle. If no workers are available the search waits at zero
   seeds per second until you enable a device or another helper joins.

Closing the panel keeps the controller connected. **Disconnect**, a controller
error or a takeover stops the distributed search and any embedded hub, even
during preparation. Start again to resume from confirmed progress.

### Help another device

Open **Help** in **Environments**, set a device name and CPU limit (one worker
by default), then pick a controller from **Nearby controllers** (use
**Refresh** to scan LAN & Tailnet again) or use **Join by address**
(`192.168.1.20:46003` or `https://...`) and choose **Join as helper**. Stop
helping before you start a local search.

Keep the panel open to see active workers, seeds tested, matches sent and
seeds per second. Closing the panel leaves the helper running. Use
**Stop helping** in Environments or Community, or quit the app to disconnect.
See the [cluster protocol](../docs/cluster-protocol.md).

## GPU acceleration

**GPU acceleration**, under Performance, lets the engine use the graphics chip for searches it can speed up. It is on by default, works during a search and never changes which seeds are found. The line below it names the device and says whether it helped; a small **GPU** tag beside the live rate shows while it is screening seeds.

The switch belongs to this PC: it is saved in `%LocalAppData%\Seed Seeker\gpu.json`, never in queries, presets, links or results files. The engine keeps its crash marker in the same folder.

`GpuController.cs` holds the logic, `GpuPresentation.cs` the wording and `GpuEngine.cs` the C ABI types, all tested off-Windows against a scripted engine. The controller configures the engine at launch without touching the GPU; the first search, or first use of the switch, probes it off the UI thread.

## Item artwork

Scouted items and requirements render the real Shattered Pixel Dungeon sprites, pulsing with the game's enchantment and curse glow colours. The atlas geometry and the glow table mirror `web/src/shared/sprites/sprites.ts` and `web/src/shared/sprites/glow.ts`.

## Colours

The app keeps Fluent's controls and materials but takes its colours from the original web app. `App.xaml` sets the accent to its green and defines the Shattered palette it used for tags and highlights: the game's yellow for qualifiers, counts and either/or capsules, its upgrade green for every "+N", a softer green for matches and applied trinkets, red for curses and Cancel Search, and violet for secrets and Arcane Resin. The dark theme uses its values; the light theme darkens each ink so it reads on a light background. Chip qualifiers, stack badges, Scout badges and the map's item card all draw the same monospace tag (`Palette.Tag`).

Requirements with several selected effects show their count inside a stationary ring, with the effect colours evenly spaced and smoothly blended around its circumference.

`items.png`, `item_icons.png`, `LICENSE.txt` and `ATTRIBUTION.md` are linked into `Assets\` from `android/app/src/main/assets/third_party/shattered-pixel-dungeon/` rather than duplicated. The artwork is GPL-3.0-or-later, so the app ships those notices and surfaces them: the sidebar footer's upstream-version link — whose text is the engine's own `shpdVersion` — opens an About dialog with the attribution and the full license text.

## Trinkets

The Trinket category selects a named trinket and supports the board’s existing OR groups. Its editor offers “Choose matching trinket at +3”, preserved in queries and share links. The engine applies a unique offered match after the first brewing opportunity; ambiguous matches apply no trinket. Scout displays the Magical Catalyst at its source and floor, with four square toggle cards and the remaining deck in one row. Click a card to apply it, or click the applied card again to deselect it. The selected card carries an “Applied +3” badge and matching cards retain a success border. SpriteView renders both sizes with nearest-neighbor scaling, and long card names shrink on one line. SSQ5 requests carry the query and optional override; the SSC8 decoder reads the selected identity, item mappings, and floor room summaries and retains SSC3–SSC7 response compatibility.

## Artifacts

The Artifact category requires a named artifact and supports floor limits, source and curse filters, and OR groups. Artifacts are single items rather than stacks. Scout uses the shared catalog and engine upgrades, including +5 Imp vault rewards, and keeps artifact matches aligned with the full manifest. Artifact queries show the measured match probability and estimated search time.

## Floor maps

Each supported Scout floor heading is a native map disclosure, retaining its feeling, region and quest labels. Floors without notable loot, including supported boss floors 5 and 15, remain available within the scouted prefix. Opening a map loads the engine's v3 scene and embedded PNGs on demand. Main/Mine/Vault area buttons follow the generated parent map's branches. Secrets start concealed and the toggle reveals rooms, doors and traps without regeneration.

Use the wheel, pinch, or the zoom menu to zoom, drag to pan, and choose **Fit map** to reset. With the map focused, press **I** to inspect the next visible item. The expanded Fluent dialog includes floor and trinket selectors, Previous/Next buttons, J/K floor navigation, and swipe navigation while fitted. Arrow keys pan, +/− zoom and 0 fits the map. Changing trinkets preserves the expanded dialog, floor, available quest area, zoom and pan while regenerating the map and Scout manifest together. Choice-group letter chips include the complete choice explanation as an accessible tooltip; alternatives conflicting with a matched choice dim to 45% opacity.

`LevelMapRenderer.cs` draws every engine layer in order, including initial contents, actor animation, tint, opacity, item glow and additive layers. Continuous particles use the engine's curves, acceleration, delayed hazard schedules, rotation, vertical scale, wall masks and chasm clipping. Geometric darkness applies last. Scenery redraws only changed cells, textures and a bounded set of documents are cached, and collapsed/offscreen/hidden views stop rendering. Windows' animation preference selects time zero. Native PNG decoding and viewport rasterization retain nearest-neighbour sampling at the display scale; no browser or asset network request is involved. See [the shared map contract](../docs/level-map-format.md) and the shipped `Assets/LEVEL-MAP-ATTRIBUTION.md` notice.

The host-compatible tests include the shipping C ABI, schema rejection, native boss/branch maps and asset hashes, rendering/animation math, concealment, additive wall masking and choice conflicts. Run `dotnet test windows/SeedSeeker.Tests` from the repository root with the Rust toolchain available. The WinUI application itself requires Windows to build and run.

## Seed information

The info button beside the scouted seed opens all potion colors, scroll runes,
and ring gems in six-column grids. Sprites use the shared journal frame metadata,
with each identity glyph flush at the top right. Search by name or appearance
to highlight matching icons. Click a sprite for its name and
appearance, also available through tooltips and accessible labels. Older scout
packets omit the control. The packaged `item-mapping-art.json` is shared with
Android, web, Linux, and macOS.

## Blanket requirements

The collapsed **Blanket Requirements** section adds conditions on items already
chosen to fulfill ordinary requirements or supply Arcane Resin. Expand it to
add or edit filters, including either/or alternatives. Each blanket applies all
its filters to one chosen item; separate blankets may use the same or different chosen items.
Blankets do not request extra copies, combined levels, or trinket selection.
At least one ordinary requirement is required to search. Saved queries, results
files, and version 9 share links preserve blankets.

## Arcane Resin

Choose **Arcane Resin** in the item list when adding a Wand requirement, or
click the resin chip to edit it. Set a minimum amount or choose **Auto** to
find enough resin to upgrade each kept wand to +3.
Extra stack copies are reserved for Blacksmith reforging: they need no resin
upgrades and cannot also be consumed as resin donors.
In a wand’s editor, **Exclude from Auto resin** keeps that wand reserved without
budgeting resin upgrades, for example when imbuing it into the staff.
**Include Mage’s starting wand** adds 2 resin from the Magic Missile wand
recovered with Wand Preservation. The preserved wand is +0 regardless of the
staff’s level; incoming resin upgrades do not transfer when imbuing.

Auto counts each kept wand once. Donor wands are consumed for resin, including
those witnessing blankets, and add no upgrade cost. Wands already at +3 or higher
need no resin. The requirement chip shows **Auto**.
Optionally limit donor wands by curse status, floor, or source. Donors must
be uncursed by default. Each surplus wand contributes `2 × (upgrade + 1)` resin;
wands reserved for ordinary requirements cannot also become resin. Resin is one
separate requirement and can be searched on its own.

The requirement can be edited or removed from the board. Saved drafts, presets,
share links, result exports, and search refinement retain its mode, amount, and filters.
Auto uses version 10 share links; the Mage credit and per-wand exclusion use
version 12, including floor requirements. Existing links remain compatible.
The chip shows **Mage +2** for the starting credit and **No resin** on excluded wands.
Scout highlights the contributing wands, and the engine supplies the match estimate.

## Trinket transmutation limits

**Allow transmutations** accepts a target in the initial offers or within at most
1–13 transmutations. The limit survives saved queries, presets, exports and share
links. Scout labels each deck position and uses a rounded square match border.
AutoTrinket retains its existing benefit rule, and the shared estimator accounts
for the complete allowed prefix. See [trinket search](../docs/trinket-offers.md).

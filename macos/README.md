# Seed Seeker for macOS

This directory contains the native SwiftUI app for Apple Silicon. The Swift package in
`SeedSeeker/` links the Rust engine statically through a small C shim.

## Requirements

- macOS 14 or newer
- Xcode with Swift 6
- Rust with the Apple Silicon target:

```sh
rustup target add aarch64-apple-darwin
```

## Build

From the repository root:

```sh
bash scripts/build-macos-app.sh
```

The app is written to `dist/Seed Seeker.app`. Local builds are ad-hoc signed. Set
`MACOS_SIGN_IDENTITY` to a Developer ID Application identity for distribution signing.

## Finder

- Open a preset to fill the search builder. Its curved arrow restores the previous
  draft. The Presets menu saves or deletes custom queries. The builder remembers
  item and floor requirements, including farming floors, between launches.
- Pick a category for a new requirement. In the editor, use ⌘F to filter that
  category and Return to select the first visible match. Use the inspector beside
  the list to set upgrades, effects, stacks, placement and other conditions.
  Drag requirements together for either/or groups. ⌘Return starts or stops a search.
- Use ⌘L to enter a seed or UTC date, or choose today’s run, another date or a
  random seed. The first result opens automatically when the scout is empty.
  The Presets back button returns to the library while keeping the session available.
- Pin results to the top of the window. J and K navigate in the displayed order.
  Pins stay in this window until Clear or close. They never reorder exported data.
  In Scout, press ⌘F to find items, sources, effects, quests, regions or floors.
  Combine words with a floor number such as `F11 chest`. Toggle the matched
  count (⇧⌘M) to show only matches. ⌘G and ⇧⌘G step through found items or
  search matches. Click a row for details and a shortcut to its floor map.
  Jump lists floors and both transmutation orders. Click the seed to
  scout another run. In an expanded map, J and K change floors. Use + and − for zoom,
  0 to fit the map and I to inspect items. Identities lets you look up potions,
  scrolls and rings by appearance or name.
- Under Rooms and feelings, use Add a floor filter to combine an exact floor
  feeling with required rooms and a group of alternatives. The floor limit
  rises automatically when needed. Reopen any filter to edit it.
- Press ⌘/ for the keyboard shortcut guide. The Copy Link menu includes
  Review & Share for a preview of a search link or JSON. Export includes the
  original query that found the results, even after the builder changes.
  Import from Clipboard accepts a search link, query JSON or exported results.

## Distributed searches

Open **Environments** in the bottom bar or Window menu and choose one role.
See [the cluster guide](../docs/cluster.md) for network details.

- **Control** — Finish or cancel local searches in all windows first.
  Choose **Start Hosting** beside **This Mac** for native helpers on your LAN
  or tailnet. Expand **Address and port** to change the default
  `0.0.0.0:46003`. The host accepts private IPv4 peers only. For browser
  helpers or a mixed cluster, paste the private link from the Bun web host
  beside **External controller**. Review the host and click **Connect**.
  This replaces the current controller. Close Environments and start a
  search in the main window. All search windows share
  the connection, with one active search at a time. Local scanning preserves
  local GPU Stage-A screening alongside this Mac’s CPU workers (using the
  **GPU acceleration** setting). Turning off **Scan locally** leaves
  the local GPU idle while helpers run CPU workers. Click the Environments
  status in the bottom bar to view live rates, tested seeds and matches,
  toggle local scans, or edit and forget helpers (including offline ones).
  Disconnecting stops any embedded hub and cancels a distributed search.
- **Help** — Nearby LAN and Tailnet controllers appear automatically under
  **Nearby controllers** (click **Join**), or enter a host address (such as
  `192.168.1.20:46003`), choose a device name and CPU worker limit (one by
  default), then **Review** and **Connect**. Closing the window leaves the
  session running. Use **Stop Helping** or quit Seed Seeker to disconnect.

Use ⌘1 for Control, ⌘2 for Help, and ⌘R to refresh nearby controllers.
In Community, filter public searches by title or activity. Set the device
name and CPU limit in the inspector. To join by invitation, paste a helper
link or choose a QR image, then review the host before connecting.
Hosts see your device name and IP address. More CPU workers use more power.

## Test

Build the Rust static library before running the Swift tests:

```sh
bash scripts/build-macos-native.sh
cd macos/SeedSeeker
swift test
```

See [`SeedSeeker/LINKING.md`](SeedSeeker/LINKING.md) for SwiftPM linking details.

`SEEDSEEKER_GPU_TESTS=1 swift test --filter GpuLiveTests` also runs a search on
this Mac's real GPU.

To inspect the native workspace at 2× in both appearances, run
`SEEDSEEKER_MAC_CAPTURES=/tmp/seed-seeker-captures swift test --filter 'WorkspaceTests|SurfaceTests'`
in the Swift package. This renders only unshown AppKit windows with isolated defaults.
Debug builds also read the existing artwork from the checkout when run outside a bundle.

The Trinket category selects one named trinket and supports the board's existing
Either/or grouping. Scout lists the four Magical Catalyst choices on the
generated floor. Use the trinket menu or item details to apply a choice at
+3. The remaining deck appears in transmutation order at the end of the list.
The native scout decoder accepts SSC4
(including the full 17-entry deck) and legacy SSC3 manifests.

The Artifacts category requires a named artifact and supports floor limits,
source and curse filters, and Either/or groups.
Scouting shows artifacts alongside other items with their generated upgrade.
Artifact searches display the engine's measured match probability.

Scout floor headings disclose inline maps, including supported boss floors in
the scouted prefix. Maps start closed; one heading can be open at a time and
the item list stays visible. Expand opens a native sheet with a floor picker, previous/next
buttons (K/J), quest branch segments and trinket shortcuts. Scroll or pinch to
zoom, drag or use arrow keys to pan, and press 0 to fit the map. Secrets start
hidden and can be revealed without regenerating the scene.
The sheet starts with the inline map's area and Secrets setting, then browses
independently. Trinket changes preserve the selected area, zoom and pan.
Opening an inline map starts loading immediately, even before scroll visibility
has updated; visibility only controls animation.

Maps use the engine's version 3 sprite scene and embedded PNG assets, including
initial containers, loot, actors, glow and continuous effects. Generation runs
away from the UI; maps and PNGs are cached, and offscreen maps pause. Reduce Motion
uses the static time-zero scene. Choice letters identify mutually exclusive rewards. When a requirement
matches, conflicting options are dimmed.
The contract is documented in [`level-map-format.md`](../docs/level-map-format.md).

## GPU acceleration

**GPU acceleration**, under Performance, is on by default and can be changed
during a search. The engine decides per query whether the GPU helps, and results
are the same either way. A **GPU** tag beside the search rate shows when it is
in use; the line under the switch says what it is doing, or why it is not used.
The setting stays on this Mac: queries, presets, share links and results files
never carry it. Nothing touches the GPU before the first search, or before the
switch is used. The engine keeps its crash marker in
`~/Library/Application Support/SeedSeeker`.

## Seed information

The **Identities** button in Scout opens a searchable list of potion colors,
scroll runes and ring gems. Each row pairs the item name with its appearance.
Control-click a row to copy that identity. The client requests SSQ5
and decodes SSC8, retaining SSC3–SSC7 compatibility and omitting the control when
legacy packets lack mappings. `build-macos-app.sh` bundles the shared artwork
metadata with the existing game atlases.

## Blanket requirements

The collapsed **Blanket Requirements** section adds conditions on items already
chosen to fulfill ordinary requirements or supply Arcane Resin. Expand it to
add or edit filters, including either/or alternatives. Each blanket applies all
its filters to one chosen item; separate blankets may use the same or different chosen items.
Blankets do not request extra copies, combined levels, or trinket selection.
At least one ordinary requirement is required to search. Saved queries, results
files, and version 9 share links preserve blankets.

## Arcane Resin

Choose **Arcane Resin** when adding a Wand requirement. Set a minimum amount or
choose **Auto** to find enough resin to upgrade each kept wand to +3.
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
links. Scout numbers each deck position and marks matches with a checkmark.
AutoTrinket retains its existing benefit rule, and the shared estimator accounts
for the complete allowed prefix. See [trinket search](../docs/trinket-offers.md).

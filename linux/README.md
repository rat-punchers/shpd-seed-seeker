# Seed Seeker for Linux

This directory contains the native Linux application. It uses GTK 4 through gtk-rs and
libadwaita-rs, follows the GNOME Human Interface Guidelines and the GNOME application-ID and
resource conventions, and is part of the root Cargo workspace. The binary is named
`seed-seeker-gtk` because the CLI already claims `seed-seeker` in the shared workspace target
directory.

## Interface

The window is an adaptive triple-pane layout built from two nested `AdwNavigationSplitView`s,
the libadwaita pattern for triple-pane navigation. Breakpoints collapse the panes into
push/pop navigation as the window narrows, down to a fully single-pane phone-sized layout.
Seed Seeker prefers its Shattered dark palette with slate surfaces, green actions,
and yellow headings. An explicit light preference in GNOME uses the corresponding
light palette.

### First search

Choose a **Quick Search** from the empty Results pane to load an editable query.
For example, the wand asks for a Wand of Disintegration at +1 or better by floor 4.
Use **Undo** in the toast to restore your previous query before editing or starting.
Press **Ctrl+Enter** to start or stop. Small windows also show **Stop Search**
above the results when the sidebar is hidden. **Ctrl+O** opens a results file.
**Ctrl+Shift+V** imports from the clipboard and **Ctrl+Shift+S** exports results.
After exporting, choose **Show in Files** to reveal the file.

Press **Ctrl+N**, then use the search icon to find a specific item across
categories. **Enter** selects the first match. **Ctrl+P** opens presets, with
an **Undo** action after deleting a saved preset. Under **Performance**,
choose a CPU limit with **Quiet**, **Balanced** or **All Cores**, or adjust
the exact worker count. Only distinct choices appear on smaller machines.

### Scout without a search

The Seed pane previews the four trinket choices for today’s UTC run. Scout it
directly or use **Random Seed**, **Paste Seed**, or drop a code or YYYY-MM-DD date
onto the pane. **Ctrl+L** focuses and selects the input. Use the calendar for
another date or the home button to return to the daily preview.

In a scouted seed, press **Ctrl+F** to find a floor by number, region or loot.
Combine terms such as `secret wand` or `ring +2` to find them on the same item.
**Only matched items** narrows the list to floors with a contributing item.
Press **Enter** to jump to the first result, or choose a floor in the list.
Open **Seed Information** to filter the appearance grid by item name, color
or rune. Press **Enter** to inspect the first match.

### Panes

- **Search** (sidebar) builds the search declaratively: a board of requirement chips, plus
  floor limit, Wandmaker quest, and blacksmith scope controls. Dropping one chip
  on another makes an either/or cluster; dragging a member back onto the board pulls it out
  again. Every drag moves one item, so a stacked chip gives up one bare copy, drawn without
  the chip's requirements while it is in flight, and keeps the rest with its requirements,
  which its dimmed chip shows meanwhile; the bin takes one item. Each chip's badges, a cluster member's too, say how many items
  of its kind it asks for and what combined upgrade level they reach. A chip opens in a dialog with category, item, tier, upgrade,
  enchantment/glyph, source, total item count, and per-item floor limit predicates.
  Artifacts require a named selection, support per-item floor limits, and
  show the Imp vault reward at +5 when scouting. Artifact match probability uses the engine's measured supply model.
  Trinkets use a named selection without equipment details. Both can join either/or clusters
  and have no item-count control. Included and user-saved presets are available from the
  sidebar and main menu; user presets can be updated or deleted. Challenges live in a
  preferences dialog, and the whole query persists across sessions in the user configuration
  directory. A Performance group sets how many search threads to spawn (hidden on a single-core
  host) and whether searches may use the GPU. Both are device-local preferences, saved in
  `preferences.json` beside the query rather than in it. The GPU switch also works during a
  search, and its subtitle says what the GPU did for the current or last one.
- **Results** streams matching seed codes from a full-seed-space production session running
  on the chosen number of cores with a rotated start, with live match probability,
  seeds-per-second, time-to-match, and a seeds-searched count. A **GPU** tag sits beside the
  speed only while the GPU is ruling out seeds. Impossible queries, empty completions, and
  worker failures each get a dedicated status page. The list shows up to 1,024 rows.
  A finishing worker can deliver extra matches. These stay in the pool for later
  searches, and the summary reports the full match count.
- **Seed** scouts one seed — typed in, or selected from the results — and lists every
  searchable item through depth 24, grouped by floor with region names, upgrade and
  enchantment tags, cursed state, source, and choice constraints. Items that jointly
  satisfy the current requirements are highlighted. Each floor heading names the region
  and any special feeling, such as Dark or Water. The magical catalyst lists its source,
  four named trinket choices and the remaining deck in transmutation order. A check
  marks a choice that meets a requirement. Select a trinket to apply it at +3. Select
  it again to remove it. As you scroll past the catalyst, a trinket menu appears in
  the seed toolbar. Choose **No trinket** there to clear the selection.
- **Environments** in the Search sidebar or main menu lets this computer control
  a distributed search or contribute CPU workers to another controller.

The engine is linked in-process through `shpd-seedfinder-session`. The shell also provides
the application lifecycle, app actions and shortcuts (with a shortcuts dialog), an About
dialog, embedded resources including per-category symbolic icons, a desktop entry, and
AppStream metadata.

Floor headings disclose an on-demand map, including empty floors and supported
boss floors within the scouted run. Maps use the engine's version 3 raised sprite
scene and embedded textures: initial items, actors, animated glows and continuous
effects retain their seeded schedules, wall occlusion and secret visibility.
Generation runs off the GTK thread with a bounded scene cache; hidden maps stop
painting, and disabling system animations samples the complete scene at time zero.

Drag to pan, scroll or pinch to zoom, and use the fit button (or `0`) to reset.
The expanded dialog shows the seed and zoom level. Click the floor title to
jump directly to a floor or step through floors with `K` and `J`. The trinket
menu updates the map and loot while keeping the current floor, zoom, pan and
selected area when it remains available. Use the area buttons to visit the
Blacksmith Mine or Imp Vault. Turn on **Secrets** to reveal hidden areas.
Load failures offer Retry. Choice-group letter chips sit beside match badges;
only alternatives conflicting with a matched choice are dimmed.

## Community

Open **Community** to see public searches asking for help. Expand **This
Computer** to set a device name and CPU limit before joining. Under **Private
Searches**, expand **Join by Link** and paste a link or local address. The host
preview omits the invitation token. Collapse the row to clear the entry.
Only connect to a host you trust. **Stop Helping** disconnects the worker.

**Host a Search** opens Environments to set up local hosting. Hosting on your
network does not publish a public listing.

## Environments

Press **Ctrl+E** to open **Environments**. Host an open cluster directly on a trusted LAN or Tailnet, or connect to an
optional [Bun web host](../docs/cluster.md) when including browser helpers.
In **Environments**, choose one role. The app never saves external controller
links.

### Control

1. Finish or stop any local search first, including checks of saved results.
   For native helpers (desktop apps, phones, or `seed-seeker --cluster-worker`),
   expand **Network Settings** to change the defaults if needed. Keep
   **Bind IPv4** as `0.0.0.0` (or blank) and port `46003` (with an optional
   host name) and click **Start Hosting** — no Bun, WASM build, or `#host=` link
   copy-paste is needed. The embedded Rust hub listens on private LAN/Tailnet
   interfaces and broadcasts its presence for auto-discovery. Alternatively,
   paste the private controller link (`/#host=…`) from an external Bun web host
   and choose **Connect** (this replaces any other controller on that host).
2. While hosting, **Helpers** shows **Broadcasting on LAN & Tailnet** with the
   reachable address and a **Copy Address** button for manual fallback.
3. Close the dialog and use **Start Search** as usual. When **Scan on this
   computer** is enabled, local scanning preserves local GPU Stage-A screening
   (using your **GPU acceleration** preference) alongside local CPU workers
   from **Workers**; turning off **Scan on this computer** keeps the local GPU
   completely idle and leaves scanning to helpers' CPU workers.
4. Use **Environments** on the window banner to return during a search. Check
   the combined and individual rates, tested seeds and matches. The live rate
   drops to zero while waiting for workers; enable local scanning or an online
   helper to continue.
5. Expand a helper, even an offline one, to change its name, worker count or
   availability. Select **Apply Changes** to send all three settings, or
   **Forget…** to disconnect and remove it from the roster. **Stop Hosting** /
   **Disconnect** releases control and stops any embedded hub. Quitting the app
   also disconnects.

Disconnecting or losing control stops the distributed search, even while
checking saved seeds. **Stop Search** keeps the matches already found and
prevents another scan from starting while the last results arrive. Start a
new search explicitly to continue locally or with a different controller.

### Help

Switching to **Help** automatically scans your LAN and Tailnet in the
background and lists discovered controllers under **Nearby Controllers** (use
**Refresh** to scan again). Choose a device name and CPU limit (one worker by
default), then click **Join** beside a compatible controller, or enter a host
address (such as `192.168.1.20:46003` or a Tailnet IP) and click
**Join cluster**. Helpers run CPU workers within that limit and return matches
to the controller. Keep the dialog open to follow active workers, tested seeds,
matches and speed. **Stop Helping**, closing the dialog or quitting the app
disconnects the helper.

## Requirements

- Rust 1.97 or newer
- GTK 4.22 or newer
- libadwaita 1.9 or newer
- `pkg-config` and `glib-compile-resources`

On Fedora 44:

```sh
sudo dnf install gcc gtk4-devel libadwaita-devel pkgconf-pkg-config
```

## Run

From the repository root:

```sh
cargo run -p shpd-seedfinder-gtk
```

GTK Inspector can be enabled while developing with `GTK_DEBUG=interactive`.

## AppImage

The AppImage builder packages the release binary, GTK, libadwaita, the Adwaita icon theme,
GSettings schemas, desktop integration metadata, and license notices. It supports native x86_64
and arm64 builds on Fedora 44:

```sh
sudo dnf install gcc curl file gtk4-devel libadwaita-devel pkgconf-pkg-config
APPIMAGE_VERSION=dev bash scripts/build-linux-appimage.sh
./dist/seed-seeker-dev-"$(uname -m)".AppImage
```

Opening `seedseeker://` share links requires the bundled desktop entry to be installed, so
AppImage users need desktop integration (for example through AppImageLauncher or `--install`
tooling) before such links launch the app.

The Release workflow runs the same builder for both architectures when a `v*` tag is pushed and
publishes the AppImages with the other GitHub Release assets. Release builds first compile the
pinned GTK and libadwaita stack against Ubuntu 24.04 so they retain an older glibc baseline;
`build-linux-appimage.sh` can use that stack locally through `APPIMAGE_GTK_PREFIX` as well.

## GPU acceleration

The `gpu` Cargo feature is on by default and links the Vulkan screening backend of
`shpd-seedfinder-session`. Building with `--no-default-features` leaves it out and hides the
switch. The app never probes the GPU at launch: it asks about the device when a search starts
or the switch is used, off the GTK thread (`src/gpu/link.rs`). The engine keeps its driver
crash marker in the app's configuration directory.

## Validate

```sh
cargo check -p shpd-seedfinder-gtk
cargo clippy -p shpd-seedfinder-gtk --all-targets -- -D warnings
cargo test -p shpd-seedfinder-gtk
# Run the Environments widget test on a GTK display with a disposable clipboard.
cargo test -p shpd-seedfinder-gtk environments::widget_tests -- --ignored --test-threads=1
# Also test scout navigation, floor search, maps, and returning home on a GTK display.
cargo test -p shpd-seedfinder-gtk scout_dock_tracks_scroll -- --ignored --test-threads=1
# Exercise the Shattered palette and live light and dark style changes.
cargo test -p shpd-seedfinder-gtk shattered_palette -- --ignored --test-threads=1
desktop-file-validate linux/data/dev.seedseeker.SeedSeeker.desktop
appstreamcli validate --no-net linux/data/dev.seedseeker.SeedSeeker.metainfo.xml
```

## Seed information

The info button beside the scouted seed opens all potion colors, scroll runes,
and ring gems directly from the engine. Each category has six columns and two
rows of sprites, with identity glyphs at the top right. The shared journal frame
metadata keeps artwork aligned with the other apps. Click a sprite to reveal its
name and appearance; tooltips and accessible labels carry the same information.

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
links. Scout labels each deck position and uses a rounded square match border.
AutoTrinket retains its existing benefit rule, and the shared estimator accounts
for the complete allowed prefix. See [trinket search](../docs/trinket-offers.md).

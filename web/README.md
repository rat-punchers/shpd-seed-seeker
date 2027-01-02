# Seed Seeker web app

Seed Seeker runs the repository's WebAssembly engine in the browser using
React 19, Vite, Tailwind CSS v4 and `@seed-seeker/design` components.

- **Find** opens in Advanced for new visitors. Search across all items, choose
  a category or select **Custom item**. **Presets & files** lists built-in
  and saved searches alongside file imports. Choosing a preset loads the
  whole search for editing. **More options** includes blanket requirements,
  quests, room filters and challenges. Choose a region to search
  through its last loot floor or use the slider for an exact limit.
  **Compare odds** shows the estimated odds for each region. Simple offers a
  shorter item list with per-item floors. Its built-in presets open in
  Advanced so all filters stay visible. Both views edit the same saved query.
- **Analyze** opens a report per seed from the engine's `seed_report`
  ([format](../docs/seed-report-format.md)). Start from a match, a code,
  a daily run, a shared link or a hero stats screenshot. Screenshot reading
  runs locally. **New seed** opens the input again. Search a report or a map
  to find an item. **Identities** reveals the potion, scroll and ring key.
  **Run settings** changes the challenges and journal for the current seed.
- **Settings**, from the gear in the header, holds what applies to every
  search: the worker count, GPU acceleration and **Environments**, a map of
  the devices sharing your search. Closing it returns to the last workspace.

Find shows scan statistics and the requested items until the first match.
The count beside **Matching seeds** updates as new seeds arrive. A green
check marks a matching item. Cursed gear has a red inventory slot and a
skull beside the curse label. Select an item to read its details.
**Pause** keeps the matches and scan progress. **Resume** continues that
tab’s original search, even after a reload or changes to the shared editor.
**New tab** keeps separate results for another search. The tab sprites show
the items each search requested. Only one search runs at a time.
**Clear results** resets the current tab without clearing the editor.
Choose **Undo** within 15 seconds to restore the last cleared or closed results.

At 1024 CSS pixels and wider, a preview appears beside the list. On smaller
screens, select a seed to open its report. **Edit search** reopens the form
and **Results** returns to the current selection. A result opened in Analyze
links back to its row. The Guide lists keyboard shortcuts.

| Shortcut                         | Action                                                 |
| -------------------------------- | ------------------------------------------------------ |
| `?`                              | Open the guide                                         |
| `/`                              | Search items, the current report or an open map        |
| `Ctrl/Cmd+Enter`                 | Start, pause or resume a search, or save a requirement |
| `Ctrl/Cmd+Z`, `Ctrl/Cmd+Shift+Z` | Undo or redo a query edit                              |
| `J`, `K`                         | Step through results in preview or Analyze             |
| `[`, `]`, `0`                    | Previous map, next map, fit to window                  |

Undo keeps up to 40 query edits in memory. A slider drag counts as one
edit. Reloading restores the saved query, presets and tabs and starts a
new undo history.

## Matching an extra wand

In **Advanced**, set the Wand of Disintegration to **Exactly +4** and the
count to **3**. Choose **Custom item** → **Wand**, leave **Any wand** selected,
set **At least +1**, and turn on **Allow matching extra copies**. Choose
**Add Requirement**. The new chip shows **Copies OK**. Either extra copy
can satisfy the +1 requirement. If neither qualifies, the search needs a
separate upgraded wand. The main +4 wand cannot fill both roles.

## Routes and share links

The build serves static shells at `/`, `/analyze`, `/find`,
`/find/advanced`, `/community` and `/settings`. The root respects saved mode and view preferences and
otherwise opens `/find/advanced`. Explicit `/find` links still open Simple.
The browser reads the route on document load, then TanStack stores drive
navigation and update the address bar.

**Share seed** opens a link such as `/analyze?seed=ABC-DEF-GHI` with the replay
settings. `challenge` can be repeated, `lore=1` selects a fresh journal,
and `trinket` identifies the selected Catalyst offer. Daily runs use
`YYYY-MM-DD` in `seed`. Query links use `/find/advanced?share=1#q=CODE`.
A search link opens the editor even when results are saved. Choose
**Results** to return to the previous list. Legacy `/?scout=…` and `/#q=…`
links also open on document load.

## Commands

From the repository root:

```bash
bun install
bun run build:wasm      # engine, editor and GPU wasm and game assets into web/
bun run dev:web         # dev server on http://localhost:46000
bun run check           # Biome
bun run check:types     # tsc -b
bun run build           # every workspace; the web app builds to web/dist
bun run test            # bun test + happy-dom
bun run test:visual     # build, then Playwright in tooling/web-visual
```

Run `bun run build:wasm` again after engine changes. The preview server
(`vite preview`, port 46001) is started by the browser tests.

## Community

The web app uses the existing cloud room and lobby Durable Objects. Browsing
`/community` fetches one snapshot for public searches, new seed codes,
search speed and the all-time helper ranking. The lobby archives shared codes
for the exact Shattered Pixel Dungeon version. Even a game patch resets the
archive. **Load older finds** fetches another page. The list refreshes
every 30 seconds while visible and stops polling in the background or while
hosting or joining through a dialog. Filtering, code recovery and the chart
run locally. A static preview without the relay shows an unavailable message.

See the [community guide](../docs/cluster.md#community-on-the-web) for
hosting, CPU limits and privacy, and the
[protocol](../docs/cluster-protocol.md#optional-cloud-community-messages)
for optional messages and retention. Browser tests use a controlled lobby
response and run a short Find search with the real engine.

## Private clusters

For native-only clusters, all native apps (desktop and mobile) and
`seed-seeker --cluster-controller --host 0.0.0.0 [--port <PORT>] --items <FILE>`
embed their own Rust hub and do not require Bun. Use the optional Bun web host
when you want browser helpers (opening `/join`), a browser controller, or a
mixed browser + native cluster: after building the app, `bun run cluster`
binds `0.0.0.0:46003` (private IPv4 peers only, broadcasting on LAN & Tailnet)
and serves the production build (or run `bun run cluster:pack` to build
`dist/seed-seeker-host.tar.gz`). See the [setup guide](../docs/cluster.md) for
native direct hosting, CLI helpers (`seed-seeker --cluster-worker`), portable
web hosting and HTTPS.

The private host marks the entry page. `src/main.tsx` consumes any `#host=`
or cloud `#join=` fragment first, then opens either the `/join` helper page or
the normal app via `src/start.tsx`. Cloud connections start when hosting,
resuming a room, or confirming a join. `scripts/cluster/` serves the static
files, LAN discovery beacon, `/cluster/info`, and WebSocket routing.
`src/features/environments/` owns controller/helper sessions, worker limits,
range assignment and progress. `EnvironmentsOverview.tsx` is the map in
Settings, and `guides.ts` opens the setup guides over any page. Find keeps the checkpoints in the ordinary
results tabs. See the [wire format](../docs/cluster-protocol.md).

## Loading and search

The shell requests the active workspace and requirement editor together.
Hovering or focusing the other mode preloads its interface. An empty new
search uses the small editor module alone. Adding a requirement loads the
search engine for a debounced estimate. Opening **Compare floor limits**
starts a temporary worker. It releases its copy of the engine after the
comparison or when the user closes it. The scan worker
pool starts on the first search. A failed engine download can be retried
without discarding the query.

## GPU acceleration

With WebGPU and the switch in Settings on, the GPU rules out seeds that
cannot match, and the scan workers test only the rest. Results are the same.

- The GPU worker is the only module that loads `gpu-pkg`. It starts with the
  first search, or when Settings opens. Without WebGPU, or with the switch
  off, nothing is downloaded.
- Each scan worker asks the GPU worker about the seeds ahead of it over its
  own `MessagePort` (`screened-windows.ts`). It never waits: without an answer
  it tests every seed itself. Segments and resuming work as without a GPU.
- `GpuScreen` checks the GPU against the CPU before its answers count, and
  declines queries it would not speed up. A GPU that fails leaves the search
  running on the CPU.
- Helping someone else's search borrows the same GPU worker
  (`gpu-loan.ts`), for room helpers and Seed Guild volunteers alike. Find
  always wins: when a search starts here it takes the GPU at once, helpers
  carry on with the CPU, and they get the GPU back when the search ends.
  Loans never change what `$gpuStatus` says about a search, only what it says
  about the hardware. A page that helps twice lends the GPU to the first.
- Leases and packets with the same query share one GPU session, so setup
  outlives short jobs. The GPU worker ends with the last helper, unless Find
  is using it.
- Hosts reject more than 5 million seeds/s. `environments/pacing.ts` holds
  reports back to 4.5 million per room lease and 4 million per guild packet.
  Room reports with a match go out at once.
- `$gpuStatus` (`gpu.ts`) is not saved, and is not part of the search state,
  which is saved with the results tabs.

## Source layout

- `src/main.tsx` starts the app. `src/index.css` defines both themes and
  imports `src/controls.css` and `src/sliders.css` for the controls.
  `src/requirements.css` styles preset previews, chips and region buttons.
  Sprite glows use the game's effect colors and timing. Reduced motion keeps
  the effect visible at a steady intensity.
- `src/workbench.css` styles the stone surfaces. `src/braziers.css` plays
  the [title scene artwork](src/art/ATTRIBUTION.md) from Shattered Pixel
  Dungeon v4.0.4. As in `Fireball.java`, the 24 frames loop at 24 fps and
  the right flame is mirrored and starts on frame 12. Narrow screens use
  the short flame. Reduced motion holds the pair on frames 0 and 12.
- `src/config.ts`: app name, `seed-seeker-v2-` localStorage keys and links.
  The only module that may read `import.meta.env`.
- `src/app/` contains the header, guide, footer and theme toggle.
  `workspaces.tsx` loads the form and content together for each mode.
  `store/` holds mode, theme, query, Find view and presets.
- `src/engine/`: the wasm wrappers (`wasm.ts`, `editor.ts`), engine
  constants, the seed-report worker and its protocol, the GPU worker
  (`gpu.worker.ts`, `gpu-screen-service.ts`), its page side (`gpu-client.ts`)
  and protocol (`gpu-protocol.ts`), and the engine's TypeScript types
  (`types/`). `pkg/`, `editor-pkg/` and `gpu-pkg/` are build output of
  `bun run build:wasm` and are not committed.
- `src/features/find/` contains quick add, query history, search controls,
  the Simple editor, results tabs, paging, file import and export, and
  the seed preview. `simple.ts` checks which queries Simple can edit.
- `src/features/advanced/`: the requirement board (`board/`), the
  requirement sheet (`sheet/`), presets, share-link import and the settings
  panels (`settings/`).
- `src/features/query/`: the query document, its codec and share links,
  validation and limits, and the item list (`item-list.ts`): every item a
  requirement can name, read from the shared core's picker. Both views search
  across families. The Advanced editor filters its choices by category.
- `src/features/search/`: the search coordinator, its workers and the
  search store, and the results tabs (`tabs.ts`), saved to localStorage.
  `gpu-control.ts` decides when the GPU works for a search, and `gpu-loan.ts`
  lends it to helpers; see above.
- `src/features/analyze/`: seed tabs, the seed field, seed share links,
  result navigation (J/K, swipe), the report worker client, the report view
  (`report/`) and the screenshot reader (`screenshot/`).
- `src/features/level-map/`: the floor map dialog, stage, settings and
  inspect panels, the `level_map` client and worker, and the canvas
  renderer (`rendering/`).
- `src/shared/`: game catalog helpers, sprites, persistent stores and small
  shared UI.
- `src/generated/`: catalog, sprite art and bounds written by
  `bun run build:wasm`; not committed.
- `public/` includes `_headers` and favicons. The wasm build copies in the
  game's runtime assets and license texts.
- `tests/`: `bun test` suites mirroring `src/`. Report tests read the
  engine's real fixtures in
  `crates/seedfinder-wasm/tests/fixtures/seed-report/`.
- `wrangler.toml`: the Cloudflare Worker `shpd-seed-seeker-v2` serving
  `dist/` at `seedseeker.nerdcoder.xyz`.

Files stay at or under 300 lines. Browser tests and canvas snapshots live in
[`tooling/web-visual`](../tooling/web-visual/README.md).

## Emerald controls

[The Blender source](../assets/emerald-controls.blend) contains two self-contained
Cycles scenes. The switch moves the stone setting and lights the gem from
below. The slider moves the reflection across the facets. Each strip has
13 frames at three times the largest CSS size. [sliders.css](src/sliders.css)
selects a frame from the switch state or slider position. Reduced motion
uses the switch endpoints and keeps the slider highlight still.

To regenerate both strips, run these commands from the repository root
with Blender 5.3, ImageMagick and libwebp.

```sh
out="$PWD/.local/emerald"
mkdir -p "$out"
blender -b assets/emerald-controls.blend -S '01  •  Emerald switch' -o "$out/switch-##" -a
blender -b assets/emerald-controls.blend -S '02  •  Slider handle' -o "$out/cap-##" -a
magick "$out"/switch-??.png -filter Lanczos -resize 192x96 +append -strip "$out/switch.png"
magick "$out"/cap-??.png -filter Lanczos -resize 96x96 +append -strip "$out/cap.png"
cwebp -m 6 -q 83 -alpha_q 100 -sharp_yuv "$out/switch.png" -o web/src/art/stone-switch.webp
cwebp -m 6 -q 83 -alpha_q 100 -sharp_yuv "$out/cap.png" -o web/src/art/stone-handle.webp
```

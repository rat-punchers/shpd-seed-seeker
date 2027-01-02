# Web app browser tests

Playwright tests for the web app, run in Chromium against the production build
served by a fresh `vite preview` process. It starts at `127.0.0.1:46001` and
uses the next available port if another checkout occupies it. The run is pinned for
reproducible pixels: UTC, `en-US`, light color scheme, reduced motion, a
1440×1200 viewport at device scale 1.

- **Canvas snapshots** compare a canvas's backing bitmap with a committed PNG
  in `snapshots/`, pixel for pixel. Each channel may differ by up to 2 of 255
  (`MAX_CHANNEL_DELTA` in `tests/helpers/canvas.ts`): Chromium on macOS arm64
  and on Linux x86-64 (CI) round alpha blending that much differently, so one
  snapshot set serves both. A larger difference falls through to the exact
  `toMatchSnapshot`, which fails and writes the diff. Reading the bitmap
  avoids viewport clipping when a map is taller than its dialog.
- **Everything else** (DOM, text, layout) is checked with assertions, not
  screenshots.

## Workspace coverage

Opening `/` with cleared storage starts Find in Advanced. Tests for Simple
set `'find-view': 'simple'` in `openApp` or use the explicit `/find` route.
Use `settleSearchResults(page, count)` before asserting result order.

- `find-start.spec.ts` covers loading, keyboard editing, query history,
  engine retry, returning from results and saved preferences.
- `find-touch.spec.ts` exercises touch input, floor estimates, layout and
  the return to a selected match from Analyze on narrow screens.
- `find-recovery.spec.ts` covers manual copying, undoing preset changes
  and the interaction between room filters and the floor limit.
- `cluster.spec.ts` and `cluster-native.spec.ts` start a private host on a
  temporary loopback port. They cover pairing, aggregate results, dropped
  progress, controller replacement and both native CLI roles. Traces and
  screenshots are off for these tests to keep one-time links out of artifacts.
- `github-star.spec.ts` checks the desktop star count fetch, compact
  formatting, reload caching, mobile deferral, API failure backoff and
  reduced-motion star swapping.
- `workbench.spec.ts` verifies both title fire strips, their frame order
  and offset, reduced motion and the space around the Analyze heading.
- `analyze-input.spec.ts`, `report-search.spec.ts` and `map-locator.spec.ts`
  cover entering a run, finding report entries and locating map features.
- `report-frame.spec.ts` checks that the first floor is visible immediately,
  the sprites are frameless and the enchantment mask, timing and reduced
  motion treatment match the game art.

## Helpers

`tests/helpers/`:

- `test.ts` and `github-stars.ts`: the shared Playwright `test` fixture stubs
  the GitHub repository API on every context so the suite never hits live rate
  limits; individual tests override it with `page.route(...)`.
- `app.ts`: `openApp(page, storage)` opens the app with cleared storage, the
  given `seed-seeker-v2-` entries, light theme and reduced motion. The GPU is
  off unless the entries say `gpu: 'on'`.
- `advanced.ts`: `selectOption(page, trigger, name)` for the Select and
  grouped pickers. Use `openPresets(page)` or `loadPreset(page, name)` for
  **Presets & files**. Loading a preset closes the panel.
  Call `openOptions(page)` before using
  `sectionToggle(page, name)` for a section inside **More options**.
- `browser-errors.ts`: `collectBrowserErrors(page)` and
  `expectNoBrowserErrors(errors)` for console errors and uncaught exceptions.
- `canvas.ts`: `waitForCanvasPaint(canvas)` and
  `snapshotCanvas(canvas, name)`.
- `fake-report-worker.ts`: `installFakeReportWorker(page, reports)` replaces
  the seed-report worker with one that answers from fixtures, using the
  protocol in `web/src/engine/report-protocol.ts`. `loadReportFixtures()`
  reads the engine's real reports from
  `crates/seedfinder-wasm/tests/fixtures/seed-report/`. Other workers stay
  real.
- `fake-gpu.ts`: `stubWebGpu(page, present)` gives the page WebGPU or takes it
  away, and `installFakeGpuWorker(page, outcomes)` replaces the GPU worker with
  one that answers the real scan workers on their ports, using the protocol in
  `web/src/engine/gpu-protocol.ts`. `fakeGpuUse(page)` counts its setups and
  screened windows. `helper-gpu.spec.ts` uses both for rooms and the Seed
  Guild, against a routed host.
- `map-fixtures.ts`: `MAP_FIXTURES`, the floor maps with committed canvas
  snapshots (main floors, the Crystal and Gnoll mines, the Imp Vault), and
  the names the app gives their map buttons and dialogs.
  `unit/map-fixtures.test.ts` checks the registry under `bun test`
  (`bun run test` from the repository root runs it).
- `map-dialog.ts`: `analyzeSeed(page, typed, seed)` with the real engine,
  `openMap(page, level)`, and pan, zoom and hover helpers that read the
  stage's `data-zoom`, `data-pan-x` and `data-pan-y`.

## First-time setup

From the repository root:

```bash
bun install
bun run build:wasm
bun run install:visual-browser
```

## Run

```bash
bun run test:visual        # build every workspace, then run the tests
bun run test:visual:only   # run against the current web/dist
```

To include browser-to-native searches in both directions, as CI does, run
from the repository root

```bash
cargo build --locked -p shpd-seedfinder-cli --no-default-features
SEED_SEEKER_CLUSTER_CLI="$PWD/target/debug/seed-seeker" bun run test:visual
```

Playwright starts and stops the preview server itself. Failures write the
actual and expected images, the pixel diff and a trace to
`tooling/web-visual/test-results/` (gitignored).

## Update snapshots on purpose

After reviewing a deliberate rendering change:

```bash
bun run test:visual:update
git diff -- tooling/web-visual/snapshots
```

Review snapshot updates as binary artifacts. Do not use them to hide
unexpected differences.

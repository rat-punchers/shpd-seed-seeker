# Search together with Environments

Host a private cluster directly from any native app (desktop or mobile) or the
native CLI, or run the optional Bun web host when you want browser controllers
or browser helpers. Pair trusted devices and start a normal search to see
combined seeds/s and one match list. Only the host needs an open port.

This prototype supports **one controller** and any number of helpers
(bounded only by the 512 KiB roster frame).
macOS, Linux, Windows, Android, iPhone, iPad, the native CLI and the web
browser can each control a search or help another device.
The public web app stays local. Its **Find → Advanced → More options →
Performance → Environments** panel links to this guide.

## 1. Start a cluster host

### Direct native hosting (no Bun required)

For native-to-native clusters (desktop apps, phones, tablets and CLI/VPS
helpers), the controller embeds its own Rust cluster hub. You do not need Bun,
a WASM build, or any `#host=` controller link copy-paste.

- **Native apps (macOS, Linux, Windows, Android, iOS)** — Finish any local
  search, open **Environments → Control**, check or edit the suggested LAN or
  tailnet IPv4 address and port (`46003`) under **Host on this device**, and
  choose **Start hosting**. (On Android use Canary or release; the debug demo
  runs sample searches. Keep mobile apps in the foreground.)
- **Native CLI** — Run with `--host <IPv4>` (and optional `--port <PORT>`):

```sh
seed-seeker --cluster-controller --host 192.168.1.20 --items query.json
```

Add `--port 46003` (with `--host`), `--workers N`, `--seeds N`, or
`--remote-only` as needed. Omit `--host` to connect to an external host link
on stdin instead.

The embedded Rust hub binds **only** private IPv4 addresses (`127.0.0.0/8`,
`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `100.64.0.0/10`), refuses
`0.0.0.0` and public IPs, validates `Host`/`Origin` and engine/version headers,
and keeps the controller credential private in memory.

### Optional Bun web host (only for browser helpers or browser controllers)

Use the Bun web host when you want browser helpers (including the `/join`
QR-code page), a browser controller, or a mixed browser + native cluster.

#### With the portable archive

Download the `seed-seeker-cluster` artifact from a successful CI run for this
revision and extract `seed-seeker-host.tar.gz`. Install [Bun](https://bun.sh/)
on the host machine and substitute your LAN or Tailscale IPv4 address:

```sh
tar -xzf seed-seeker-host.tar.gz
bun seed-seeker-host/host.js --host 192.168.1.20
```

Keep the extracted directory together. It bundles the web UI, WASM engine and
game assets.

#### From the repository

Install Bun, Rust with the `wasm32-unknown-unknown` target, and `wasm-pack`.
From the repository root, run:

```sh
bun install --frozen-lockfile
bun run build:wasm
bun run build
bun run cluster -- --host 192.168.1.20
```

To build `dist/seed-seeker-host.tar.gz`, run `bun run cluster:pack` after the
build. Rebuild and repack together after engine changes.

### Pick a network

- **Same computer** — use `127.0.0.1` (default when omitting `--host` on the
  Bun web host) to try the workflow locally.
- **LAN** — use the host's IPv4 address in `10.0.0.0/8`, `172.16.0.0/12` or
  `192.168.0.0/16`. Direct HTTP and WebSocket traffic is **unencrypted**.
  Use a trusted network. Allow TCP 46003 only from your helpers.
- **Tailnet** — use the host's address from `tailscale ip -4` in
  `100.64.0.0/10`. Connect helpers to the same tailnet. Tailscale encrypts the
  connection between machines. Check that your access rules allow the port.
- **HTTPS (Bun web host)** — place an existing private HTTPS reverse proxy on
  the host and run `bun run cluster -- --origin https://machine.example.ts.net`
  with your exact HTTPS origin (no path or trailing slash). Forward all routes
  to `http://127.0.0.1:46003`, preserve the original `Host` header and support
  WebSocket upgrades on `/cluster/socket`. Use a publicly trusted certificate
  for native helpers. This keeps the host bound to loopback.

Use `--port` to change the default port (`46003`). Both hosts refuse `0.0.0.0`
and public IPv4 binds. Keep clusters private; avoid public tunnels and port
forwarding.

## 2. Choose a controller

- **Desktop native app (macOS, Linux, Windows)** — Finish any local search,
  open **Environments → Control** (locations below), and click **Start hosting**
  under **Host on this device** for direct native hosting. Or paste the private
  controller link from a Bun web host to coordinate browser + native helpers.
  Invite helpers, then close the panel to run a normal search.
- **Mobile native app (Android, iOS)** — Finish any local search, open
  **Environments → Control**, and tap **Start hosting** under **Host on this
  device** for direct native hosting, or paste the private controller link from
  a Bun web host, verify the destination and connect. Keep the app in the
  foreground. On Android use Canary or release; the debug demo runs sample
  searches.
- **Native CLI** — Pass `--host <IPv4>` (optionally with `--port <PORT>`) to
  host directly, or omit `--host` and paste an external controller link at the
  prompt:
  `seed-seeker --cluster-controller [--host <IPv4> [--port <PORT>]] --items <FILE>`
  (for example
  `seed-seeker --cluster-controller --host 192.168.1.20 --items query.json`).
  Use `invite`, `list`, `start`, `stop`, and `help` interactively. Use
  `--remote-only` to disable local scans or `--seeds 512` for a short run
  starting at `AAA-AAA-AAA`. Matches go to stdout; status and invitations go to
  stderr.
- **Browser (Bun web host)** — Keep the host terminal running, open the printed
  private controller link in one tab, and choose **Find → Environments → Pair
  device**. Anyone with that `#host=` link can take control of the Bun host.

## 3. Pair helpers

**Share only the one-time helper link** (`http://<ip>:<port>/join#join=<token>`).
Each invitation expires in five minutes and works once. Generate a fresh link
for every helper, or revoke an unused invitation. In a native app, choose
**Help** before pasting.

| Helper | How to join |
| --- | --- |
| [macOS](../macos/README.md) | Open **Environments** in the bottom bar or Window menu and paste the invitation. |
| [Linux](../linux/README.md) | Open **Environments** in the Query sidebar or main menu and paste the invitation. |
| [Windows](../windows/README.md) | Open **Environments** beside Query and paste the invitation. |
| [Android](../android/README.md), [iPhone or iPad](../ios/README.md) | In **Finder → More options → Environments**, paste the invitation, verify the host and join. Grant local network access if prompted. |
| Native CLI / headless VPS | Run `seed-seeker --cluster-worker --name VPS --workers 2` and paste the invitation at the prompt. |
| Web browser (Bun web host) | Scan the QR code or open the invitation. Pick a name and CPU limit, then **Join cluster**. Keep the tab visible and the screen awake. |

For apps and terminals, copy the **original link**. Browsers remove the
private fragment from the address bar on arrival. Keep links out of shell
arguments, screenshots and logs.

For headless or VPS helpers, download a CLI binary from GitHub Releases or
build it with
`cargo build --release --locked -p shpd-seedfinder-cli --no-default-features`
(`target/release/seed-seeker`). Helpers run CPU workers, starting at one worker
by default (up to 1,024 per helper). Use matching Seed Seeker
versions on both ends.

## 4. Start, change or pause a search

1. Choose requirements in Find and start the search. The controller assigns
   distinct seed ranges to each worker. Faster workers receive larger ranges.
2. **Environments** shows ready and searching devices, recent seeds/s, tested
   counts and matches for this run. Find's progress counts only confirmed work.
   A helper's own counters cover its pairing and can include work sent just
   before a disconnection.
3. Adjust helper worker counts within their approved limits, rename devices, or
   switch them off and on during the search. Native **app** controllers
   preserve local GPU Stage-A screening when **Scan on this device** (local
   scanning) is enabled, using the device's GPU setting alongside its CPU
   workers, and keep the local GPU completely idle when off. CLI
   `--cluster-controller` and all helpers run CPU workers only (pass
   `--remote-only` in the CLI to leave scans to helpers). A browser controller
   can also use WebGPU in a secure context.
4. **Pause** stops all assignments. **Resume** continues from the confirmed
   checkpoint. Changing the query starts a fresh traversal. Normal result
   limits, export, refinement and analysis controls still apply.
5. **Stop helping** or Ctrl+C unpairs a helper. Closing a native helper panel
   also stops it. Phone apps keep the screen awake while helping; leaving the
   app disconnects either role and cancels a distributed search on a
   controlling phone. Use **Forget** on the controller to remove a helper.
   Disconnect or press Ctrl+C to stop hosting.

## Recovery and trust

Disconnected helpers try to reconnect. A browser helper asks for confirmation
after a reload. If a slot fails or reports no progress for 20 seconds, Find
redistributes its unconfirmed work. With no usable workers the search waits;
enable a device, pair another one or toggle a failed device off and on. An
abrupt exit can leave an offline entry until you forget it.

Hosts store pairings in memory; restarting requires fresh links. A controller
browser saves results and checkpoints in local storage for that origin.
Opening an external controller link in a second tab or app displaces the
previous controller and stops its distributed search. Native apps keep their
usual single resume position, deduplicate matches, and stay connected between
searches until you disconnect or exit (resetting live counters on each new
scan). Android and iOS save results about every 15 seconds and advance the
saved position only after draining pending matches; neither automatically
resumes locally after an unexpected close.

Only invite trusted devices: they receive query documents and seed ranges.
The controller validates assignments, progress boundaries, seed codes and
trinket offers, but trusts helpers to run the engine honestly. The embedded
Rust hub checks `native/<version>/<SHPD_VERSION>`, while the Bun web host
checks both WASM hashes (for browser helpers) and native versions. Two
development builds with the same versions should come from the same revision.

See the [protocol and native API](cluster-protocol.md) for details.

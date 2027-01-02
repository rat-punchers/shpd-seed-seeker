# Search together with Environments

Host an open LAN/Tailnet cluster directly from any native app (desktop or
mobile) or the native CLI, or run the optional Bun web host when you want
browser controllers or browser helpers. Start hosting on one device, and
helpers on your LAN or Tailnet discover and join immediately — no pairing code,
expiration timer, or QR code needed. Only the host needs an open port.

This supports **one controller** and any number of helpers (bounded only by the
512 KiB roster frame). macOS, Linux, Windows, Android, iPhone, iPad, the native
CLI and the web browser can each control a search or help another device.

## Your own devices on the web

Open **Settings → Environments** from the gear at the top of any page. The map
shows every device working on your search, whether it is ready, searching or
offline, and its seeds/s.

- **Phone or computer** creates a private room with a QR code and link. Open it
  on the other device and confirm to start helping.
- **Server or faster PC** walks through installing the CLI, running
  `seed-seeker serve` and opening its private link over your LAN, Tailscale or
  SSH.
- **Help it from here** lends this browser’s CPU to a search running elsewhere.
  It keeps helping while you use the rest of the site. Keep the tab open.
- Select a connected device to rename it, limit its workers or forget it. Its
  switch pauses it. **Who can join** manages the link and public listing.

## Community on the web

Open **Community** at `/community` (or `/help`) to see public searches, shared
finds, speed stats, and the all-time helper leaderboard.

- **Help** opens the CPU and device settings; work starts only after **Start
  helping**. Close the dialog or choose **Stop helping** to disconnect.
- **Join by link** accepts a same-site cloud room link or QR scan (camera or
  image). A private host’s link opens the matching guide from Settings.
- **Host a search → Create private room** starts a cloud room. Choose **Create
  reusable link** to share privately with friends (with QR code and link
  rotation) or **List in Community** to publish the room so anyone can join.
  Visitors see the title, targets, floor limits, challenges, progress and up to
  three recent codes per update. Shared codes stay public until Seed Seeker
  switches to a new Shattered Pixel Dungeon version.
- **Seed Guild (Volunteer)** helps publicly listed rooms and players who turn on
  **Community boost** in Find, pausing automatically while your own Find search runs.
- **Optional helper profile** lets you link devices with a private recovery
  code for all-time leaderboard credit (no account reset; guests can help
  without one).

## 1. Start a cluster host

### Direct native hosting (no Bun required)

For native-to-native clusters (desktop apps, phones, tablets and CLI/VPS
helpers), the controller embeds its own Rust cluster hub. You do not need Bun,
a WASM build, or any link copy-paste.

- **Native apps (macOS, Linux, Windows, Android, iOS)** — Finish any local
  search, open **Environments → Control**, and choose **Start hosting** under
  **Host on this device**. By default it binds `0.0.0.0:46003`, broadcasts on
  your LAN and Tailnet, and accepts private IPv4 peers only. (You can also
  override the bind address to a single interface or `127.0.0.1`.) On Android
  use Canary or release; the debug demo runs sample searches. Keep mobile apps
  in the foreground.
- **Native CLI** — Run with `--host` (defaults to `0.0.0.0` when omitted or
  given `--host 0.0.0.0`, or specify a single private IPv4):

```sh
seed-seeker --cluster-controller --host 0.0.0.0 --items query.json
```

Add `--port 46003` (with `--host`), `--workers N`, `--seeds N`, or
`--remote-only` as needed. Omit `--host` to connect to an external Bun
controller link on stdin instead.

The embedded Rust hub accepts **only** private IPv4 peers (`127.0.0.0/8`,
`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `100.64.0.0/10`), validates
`Host`/`Origin` and engine/version headers, responds to UDP discovery on port
`46003` and `GET /cluster/info` for Tailnet peer discovery, and keeps the
controller credential private in memory.

### Optional Bun web host (only for browser helpers or browser controllers)

Use the Bun web host when you want browser helpers (opening `/join`), a browser
controller, or a mixed browser + native cluster.

#### With the portable archive

Download the `seed-seeker-cluster` artifact from a successful CI run for this
revision and extract `seed-seeker-host.tar.gz`. Install [Bun](https://bun.sh/)
on the host machine and run:

```sh
tar -xzf seed-seeker-host.tar.gz
bun seed-seeker-host/host.js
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
bun run cluster
```

To build `dist/seed-seeker-host.tar.gz`, run `bun run cluster:pack` after the
build. Rebuild and repack together after engine changes.

### Pick a network

- **LAN & Tailnet (default `0.0.0.0`)** — listens on all interfaces while
  restricting TCP and WebSocket connections to private IPv4 peers (`127/8`,
  `10/8`, `172.16/12`, `192.168/16`, `100.64/10`), broadcasts UDP discovery on
  port `46003` on the LAN, and serves `GET /cluster/info` for Tailnet peers.
  Direct LAN HTTP/WebSocket traffic is **unencrypted**; Tailscale encrypts
  Tailnet traffic between machines. Allow TCP & UDP `46003` on your firewall.
- **Single interface or loopback** — pass `--host 127.0.0.1` for local testing
  (disables UDP broadcast), or `--host <private-ipv4>` to bind one interface.
- **HTTPS (Bun web host)** — place an existing private HTTPS reverse proxy on
  the host and run `bun run cluster -- --host 127.0.0.1 --origin https://machine.example.ts.net`
  with your exact HTTPS origin (no path or trailing slash). Forward all routes
  to `http://127.0.0.1:46003`, preserve the original `Host` header and support
  WebSocket upgrades on `/cluster/socket`. Use a publicly trusted certificate
  for native helpers. This keeps the host bound to loopback.

Use `--port` to change the default port (`46003`). Both hosts refuse public
IPv4 binds and reject public peer connections. Keep clusters private; avoid
public tunnels and port forwarding.

## 2. Choose a controller

- **Desktop native app (macOS, Linux, Windows)** — Finish any local search,
  open **Environments → Control**, and click **Start hosting** under **Host on
  this device**. Or paste the private controller link from a Bun web host to
  coordinate browser + native helpers. Close the panel to run a normal search.
- **Mobile native app (Android, iOS)** — Finish any local search, open
  **Environments → Control**, and tap **Start hosting** under **Host on this
  device** (or paste a Bun controller link). Keep the app in the foreground. On
  Android use Canary or release; the debug demo runs sample searches.
- **Native CLI** — Pass `--host 0.0.0.0` (or a specific IPv4 and optional
  `--port <PORT>`) to host directly, or omit `--host` and paste an external Bun
  controller link at the prompt:
  `seed-seeker --cluster-controller [--host <IPv4> [--port <PORT>]] --items <FILE>`.
  Use `list`, `start`, `stop`, and `help` interactively. Use `--remote-only` to
  disable local scans or `--seeds 512` for a short run starting at
  `AAA-AAA-AAA`. Matches go to stdout; status goes to stderr.
- **Browser (Bun web host)** — Keep the host terminal running, open the printed
  private controller link in one tab, and open **Settings → Environments** to
  see connected helpers. **Phone or computer** there shows the `/join` URL for
  browser helpers. Anyone with
  that `#host=` link can take control of the Bun host.

## 3. Join as a helper

Helpers on the same LAN discover broadcasting controllers automatically via UDP
on port `46003`. Desktop and CLI helpers on a Tailnet also discover online
Tailscale peers serving `GET /cluster/info` on port `46003`. For mobile Tailnet
helpers or custom ports, enter the host address directly (for example
`192.168.1.20` or `100.64.0.5:46003`). For cloud rooms, pick a public search in
**Community** or paste/scan a room link (`https://.../join?room=<id>#join=<token>`).

| Helper | How to join |
| --- | --- |
| [macOS](../macos/README.md) | Open **Environments → Help**, tap **Join** on a discovered controller, or enter a host address. |
| [Linux](../linux/README.md) | Open **Environments → Help**, click **Join** on a discovered controller, or enter a host address. |
| [Windows](../windows/README.md) | Open **Environments → Help**, click **Join** on a discovered controller, or enter a host address. |
| [Android](../android/README.md), [iPhone or iPad](../ios/README.md) | In **Finder → More options → Environments → Help**, tap **Join** on a discovered LAN controller, or enter a LAN/Tailnet host address. Grant local network access if prompted. |
| Native CLI / headless VPS | Run `seed-seeker --cluster-worker --name VPS --workers 2` to auto-discover, or pass `--host 192.168.1.20` (or `100.x.y.z:46003`). |
| Web browser (Bun web host) | Open `http://<host-ip>:46003/join` in a browser, pick a name and CPU limit, then click **Join cluster**. Keep the tab visible and the screen awake. |

For headless or VPS helpers, download a CLI binary from GitHub Releases or
build it with
`cargo build --release --locked -p shpd-seedfinder-cli`
(`target/release/seed-seeker`). Add `--no-default-features` to leave out GPU
support. Helpers start at one CPU worker by default (up to 1,024 per helper)
and also use a GPU for searches it speeds up. In the CLI, `--no-gpu` keeps
`--cluster-worker` and `volunteer` on the CPU, and `--gpu` stops with an error
if there is no usable GPU. In the apps, helping follows the GPU setting. Use
matching Seed Seeker versions on both ends.

## 4. Start, change or pause a search

1. Choose requirements in Find and start the search. The controller assigns
   distinct seed ranges to each worker. Faster workers receive larger ranges.
2. **Environments** shows ready and searching devices, recent seeds/s, tested
   counts and matches for this run. Find's progress counts only confirmed work.
   A helper's own counters cover its session and can include work sent just
   before a disconnection.
3. Adjust helper worker counts within their approved limits, rename devices, or
   switch them off and on during the search. Native **app** controllers
   preserve local GPU Stage-A screening when **Scan on this device** (local
   scanning) is enabled, using the device's GPU setting alongside its CPU
   workers, and keep the local GPU completely idle when off. CLI
   `--cluster-controller` runs CPU workers only (pass `--remote-only` to leave
   scans to helpers). A browser controller
   can also use WebGPU in a secure context.
4. **Pause** stops all assignments. **Resume** continues from the confirmed
   checkpoint. Changing the query starts a fresh traversal. Normal result
   limits, export, refinement and analysis controls still apply.
5. **Stop helping** or Ctrl+C disconnects a helper. Closing a desktop or iOS
   helper panel also stops it. On Android, helping runs in a foreground service
   with the screen off and keeps reconnecting across temporary drops until you
   stop it (in the app or notification) or the controller removes it or
   restarts its session; iPhone/iPad helpers and controlling phones keep the
   screen awake and disconnect when backgrounded (cancelling a distributed
   search on a controlling phone). Use **Forget** on the controller to remove a
   helper. Disconnect or press Ctrl+C to stop hosting.

## Recovery and trust

Disconnected helpers try to reconnect automatically using their session grant.
A browser helper asks for confirmation after a reload. If a slot fails or
reports no progress for 20 seconds, Find redistributes its unconfirmed work.
With no usable workers the search waits; enable a device, join another one or
toggle a failed device off and on. An abrupt exit can leave an offline entry
until you forget it.

Private LAN hosts keep helper sessions in memory; restarting starts a fresh
roster. A controller browser saves results and checkpoints in local storage for
that origin. Opening an external controller link in a second tab or app
displaces the previous controller and stops its distributed search. Native apps
keep their usual single resume position, deduplicate matches, and stay
connected between searches until you disconnect or exit (resetting live
counters on each new scan). Android and iOS save results about every 15 seconds
and advance the saved position only after draining pending matches; neither
automatically resumes locally after an unexpected close.

Helpers only receive seed search queries and seed ranges, and cannot run
arbitrary code or take over controller privileges (the controller token stays
private). In cloud and community searches, the browser controller re-verifies
every match reported by remote helpers locally using its own WASM engine and
faults any helper that submits an unverified match. The embedded Rust hub
checks `native/<version>/<SHPD_VERSION>`, while the Bun web host and Cloudflare
Durable Objects relay check both WASM hashes (for browser helpers) and native
versions. Two development builds with the same versions should come from the
same revision.

See the [protocol and native API](cluster-protocol.md) for details.

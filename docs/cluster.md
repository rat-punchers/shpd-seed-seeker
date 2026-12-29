# Search together with Environments

Run one private host on a computer you trust. Connect a controller, pair
devices and start a normal search. You can watch the combined rate and use
the usual results and analysis tools. Only the host needs an open port.

This prototype supports **one controller** and up to **16 helpers**.
The browser, Android, iPhone, iPad, macOS, Windows, Linux and native CLI
can each control a search or help another device. A headless Bun worker
can help without a desktop or native build.
The public web app stays local. Its **Find → Advanced → More options →
Performance → Environments** panel links to this guide.

## 1. Start the private host

### With the portable archive

Download the `seed-seeker-cluster` artifact from a successful CI run for this
revision. Unzip it. Install [Bun](https://bun.sh/) on the host machine and
use your own LAN or Tailscale IPv4 address in place of the example.

```sh
tar -xzf seed-seeker-host.tar.gz
bun seed-seeker-host/host.js --host 192.168.1.20
```

Keep the extracted directory together. The host includes the browser app,
engine and game assets. The other archive is for a headless helper.

### From the repository

Install Bun, Rust with the `wasm32-unknown-unknown` target, and `wasm-pack`.
From the repository root, run

```sh
bun install --frozen-lockfile
bun run build:wasm
bun run build
bun run cluster --host 192.168.1.20
```

To make both portable archives, run `bun run cluster:pack` after the build.
Look in `dist/`. Rebuild and repack together after engine changes.

### Pick a network

- **Same computer** — omit `--host` for loopback. Open an invitation in a
  second tab to try the workflow. The startup message suggests other local
  addresses you can choose when restarting.
- **LAN** — use the host's IPv4 address in `10.0.0.0/8`, `172.16.0.0/12` or
  `192.168.0.0/16`. Direct HTTP and WebSocket traffic is **unencrypted**.
  Use a trusted network. Allow TCP 46003 only from your helpers.
- **Tailnet** — use the host's address from `tailscale ip -4` in
  `100.64.0.0/10`. Connect the helpers to the same tailnet. Tailscale
  encrypts the connection between machines. Check that your access rules
  allow the helpers to reach the host's port.
- **HTTPS** — use an existing private HTTPS reverse proxy on the host.
  Run `bun run cluster --origin https://machine.example.ts.net` with your
  exact HTTPS origin, without a path or trailing slash. Forward all routes
  to `http://127.0.0.1:46003`, preserve the original Host header and support
  WebSocket upgrades on `/cluster/socket`. Use a publicly trusted certificate
  for native helpers. This option keeps the host bound to loopback.

Use `--port` to change the default port. The host refuses wildcard and public
IPv4 binds. Keep it private. Avoid public tunnels and port forwarding.

## 2. Choose a controller

Keep the host terminal running. Anyone with its **private controller link**
can take control of the cluster. Use that link on just one device.

- **Browser** — Open the printed link and keep the tab open. Choose
  **Find → Environments → Pair device**.
- **Native app** — Finish any local search and open **Environments** at the
  location in the table below. Choose **Control**, paste the controller link,
  check the destination and connect. Use the invitation or pairing button
  to add each helper. Close the panel to run a normal search. Reopen it to
  see progress or edit a device. Keep a phone or tablet in the foreground.
  On Android use Canary or release. The debug demo runs sample searches.
- **Native CLI** — Run `seed-seeker --cluster-controller --items query.json`
  with a [search query](../README.md#search-queries). Paste the printed
  link at the prompt. Enter `invite`, pair a helper and enter `list` to see
  its ID. Enter `start` to search and `stop` to finish. Use `help` for
  commands to change the worker count or disable a device. Use
  `--remote-only` to start with local scans disabled or `--seeds 512` for a
  short run starting at `AAA-AAA-AAA`. Seed codes and any selected trinket
  IDs go to standard output. Status and invitations go to standard error.

## 3. Pair helpers

**Share only the one-time helper link.** Each invitation expires in five
minutes and works once. Generate a fresh link for every helper, or revoke
an unused invitation. In a native app, choose **Help** before pasting.

| Helper | How to join |
| --- | --- |
| Web browser | Scan the QR code or open the invitation. Pick a name and CPU limit, then **Join cluster**. Keep the tab visible and the screen awake. |
| [Android](../android/README.md), [iPhone or iPad](../ios/README.md) | In **Finder → More options → Environments**, paste the invitation, verify the host and join. Grant local network access if prompted. |
| [macOS](../macos/README.md) | Open **Environments** in the bottom bar or Window menu and paste the invitation. |
| [Linux](../linux/README.md) | Open **Environments** in the Query sidebar or main menu and paste the invitation. |
| [Windows](../windows/README.md) | Open **Environments** beside Query and paste the invitation. |
| Native CLI | Run `seed-seeker --cluster-worker --name VPS --workers 2` and paste the invitation at the prompt. |
| Headless Bun | Extract `seed-seeker-worker.tar.gz`, then run `bun seed-seeker-worker/worker.js --name VPS --workers 2` and paste the invitation. |

For apps and terminals, copy the **original link**. Browsers remove the
private fragment from the address bar on arrival. If **Copy** only selects
the field on HTTP, use the system copy command. Keep links out of shell
arguments, screenshots and logs.

The native CLI can be built with
`cargo build --release --locked -p shpd-seedfinder-cli --no-default-features`.
The executable is in `target/release/`. For a Bun helper in a built checkout,
run `bun run cluster:worker --name VPS --workers 2`.
Helpers start at one CPU worker by default. Choose at most 32, subject to the
device's available CPUs. Use matching builds of Seed Seeker on both ends.

## 4. Start, change or pause a search

1. Choose requirements in Find and start the search. The controller assigns
   distinct seed ranges to each worker. Faster workers receive larger ranges.
2. **Environments** shows the devices that are ready or searching, their
   recent seeds/s, tested counts and matches for this run. Find's progress
   counts only confirmed work. A helper's own counters cover its pairing
   and can include work sent just before a disconnection.
3. Adjust helper counts within their approved limits, rename devices, or
   switch them off and on during the search. Turn off **This device** to
   leave new scans to helpers. The controller still manages results and
   checks saved matches when the query changes. Native cluster searches
   use CPUs. A browser controller can also use WebGPU where available in a
   secure browser context. Standalone GPU settings stay unchanged.
4. **Pause** stops all assignments. **Resume** continues from the confirmed
   checkpoint. Changing the query starts a fresh traversal. The normal Find
   result limit, export, refinement and analysis controls still apply.
5. **Stop helping** or Ctrl+C unpairs a helper. Closing a native helper
   panel also stops it. The native phone apps keep the screen awake while
   helping. Leaving the app disconnects either role and cancels a distributed
   search on a controlling phone. Searching can heat a phone and drain its
   battery. Use **Forget** on the controller to remove a helper. Stop the
   host with Ctrl+C.

## Recovery and trust

Disconnected helpers try to reconnect. A browser helper asks for confirmation
after a reload. If a slot fails or reports no progress for 20 seconds, Find
redistributes its unconfirmed work. With no usable workers the search waits.
Enable a device, pair another one or toggle a failed device off and on.
An abrupt exit can leave an offline entry until you forget it.

The host stores pairings in memory. Restarting it requires fresh links.
The controller browser saves results and checkpoints in local storage for
that origin. Keep the same browser, address and port to resume. The public
site and other origins have separate saved data. Export important results.
Opening the controller link in a second tab or app displaces the previous
controller and stops its distributed search. Saved data stays on the original
device. Native apps keep their usual single resume position. If workers
finish out of order, resuming can retest seeds beyond the first gap.
The apps deduplicate matching seeds. A native controller stays connected
between searches until you disconnect or exit. Its live counters reset on
each new native scan, including when an app reopens a saved checkpoint.

Android and iOS save results about every 15 seconds during a distributed
search. They advance the saved position only after collecting all pending
matches from a stopped or completed scan. If the app closes unexpectedly,
reconnect the controller and start the search again. It may repeat work
since the last saved position. Neither app automatically switches the
search to local workers on relaunch.

Only invite trusted devices. They receive query documents and seed ranges.
The controller checks assignments, progress boundaries, seed codes and
trinket offers. It trusts helpers to run the engine honestly. A faulty or
dishonest helper could omit a match. Browser and Bun workers must have the
same WASM hash. Native helpers check the application and game versions, so
two development builds with the same versions should use the same revision.

See the [protocol and native API](cluster-protocol.md) for details.

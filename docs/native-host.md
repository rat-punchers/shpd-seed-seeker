# Host the native CLI over SSH

SSH into the machine that will do the work and run

```sh
seed-seeker serve
```

It prints private links and asks nothing. Open one and choose in the browser
whether this machine searches, volunteers, helps another device or hosts
helpers. Leave SSH connected while working. Ctrl+C stops the process.

## Where will you start the search?

**On your phone or Mac in the Seed Seeker app**

1. On the phone or Mac, choose **Environments → Control → Start hosting**.
   Leave the app running. The helper count starts at zero.
2. On the server, run `seed-seeker --cluster-worker -i` and select **Help**
   followed by that device’s name. If it is missing, choose **Refresh list** or
   **Help by entering a host address** and paste the address shown by the app.
   Use its Tailscale IPv4 with the same port when away from the LAN. You can
   also run `seed-seeker serve` and help the device from the browser.
3. When the server appears under **Helpers**, start a search in the app’s
   main window. Results appear there. Turn off **Scan on this device** if
   only the server should work. Native helpers contribute CPU workers
   and, for searches it speeds up, their GPU.

**In a browser, using the server’s native engine**

1. Run `seed-seeker serve`.
2. Open the private **LAN** link on the same trusted network, **Tailnet**
   over Tailscale, or **Local** on the server itself. Open the entire link,
   including the part after `#`. Anyone with the link can control the host.
3. Use the full Seed Seeker web app — **Find** (Simple and Advanced boards),
   **Analyze** (seed reports, trinkets, and interactive **Level Map**),
   **Community**, **Seed Guild**, and **Environments** — backed directly by
   the server’s native CLI engine.

The browser needs no installation, search WebAssembly, or WebGPU. Release
binaries embed the built Seed Seeker web app directly and run searches,
filtering, seed reports, and floor maps on the host’s native x86-64 or ARM64
engine with automatic Metal, Vulkan, or DX12 GPU screening and CPU fallback.
Add `--workers 4` to limit CPU use, `--no-gpu` to lock GPU screening off, or
`--web-dir DIR` to serve an unpacked `web/dist` directory instead of the
embedded bundle.

## Direct commands and network access

- `seed-seeker serve` has no terminal menu, so `serve -i` is an error.
  `--non-interactive` is still accepted and changes nothing.
- `seed-seeker --cluster-worker -i` opens a device picker, without a web
  server. Over a single SSH command it needs `ssh -t`. For a known host, use
  `seed-seeker --cluster-worker --host 192.168.1.5:46003 --name Server
  --workers 4`. Replace the example address.
- By default the web app binds port 46004 on loopback and detected LAN and
  Tailscale IPv4 addresses. Restart after changing networks.
- `--cluster` also starts the helper hub on port 46003, so other devices can
  find this host and help it straight away. Without it, start hosting from the
  browser. Helpers receive the search query. `--no-cluster` is still accepted
  and is the default.
- `--local` restricts web access to loopback. `--host IP` binds one address,
  `--lan` explicitly binds all IPv4 interfaces, including any public ones.
  Change the web port with `--port`. A port of 0 picks a free port. Without
  any of these options, `serve` in a terminal also picks a free web port when
  the default is busy.
- Direct access uses plain HTTP. Use only trusted networks. For an SSH
  tunnel with no LAN listeners, run this from your laptop and open the
  **Local** link. The private link changes on every start.

```sh
ssh -t -o ExitOnForwardFailure=yes -L 46004:127.0.0.1:46004 user@box seed-seeker serve --local
```

All connected browsers share one in-memory search on the host. Build simple or
advanced queries, compare floor odds, refine and resume searches, inspect
matching seeds with full reports and interactive level maps, or import and
export results files. Close the browser and reopen the private link to check
progress. Save results before starting another search or stopping the host.
The search stops at 1,024 matches.

From a source checkout with Bun and Rust installed, build the web app once and
start the native host:

```sh
bun run build
cargo run --release -p shpd-seedfinder-cli -- serve
```

## Community, Seed Guild, and Environments

The browser controls the machine running the CLI. Start with a local search,
or open **Community** / **Environments** and choose a role before launching a
search.

- **Control** starts a discoverable LAN and Tailnet cluster on port 46003.
  Keep `0.0.0.0` to accept private peers on all IPv4 interfaces or enter the
  host’s LAN or Tailscale IPv4. Apps and CLI helpers connect to the cluster
  address. They never need your private web link. You can also paste the
  private controller link from an external cluster to take over its searches.
- **Help** discovers nearby hosts or accepts an address, HTTPS origin or
  room invitation. Choose a name and CPU limit for this machine.
- **Community & Seed Guild** browses public rooms, shows live Seed Guild pool
  status, offers scheduled or continuous volunteering, and lets you open a
  cloud room with optional invite links, link rotation, and public listing.
  These features contact the production relay from the CLI host and require a
  compatible Seed Seeker version. Set `SEED_SEEKER_CLOUD_ORIGIN` on the CLI to
  use another compatible relay. Share only the helper invitation. Helpers
  receive the search query. Public listings include progress and up to three
  recent seed codes per update. Published codes can remain visible after
  closing the room.

Controllers can change helper worker counts, disable or remove helpers, and
turn off local work to search exclusively on helpers.

To switch roles, choose the new one. A cluster with no connected helpers, or a
cloud room that is not shared, closes automatically. The host refuses and names
what to stop while a search is running, helpers are connected, a room is
shared, or the machine is helping or volunteering.

Closing the browser leaves the CLI running, including any volunteering. Use
**Stop helping** or stop the process to end it.

For an SSH-only setup, keep the browser on loopback and start hosting from
**Control**. Only the cluster needs a reachable private address. Discovery
depends on the host network. If discovery fails, enter the private address
and port directly.

## Connect from the public website

To start the web host and a discoverable LAN and Tailnet cluster, and forward
both ports to your laptop, use this single command:

```sh
ssh -t -o ExitOnForwardFailure=yes -L 46004:127.0.0.1:46004 -L 46003:127.0.0.1:46003 user@box seed-seeker serve --local --cluster --non-interactive
```

- **Run searches on the remote CPU or GPU** by opening the private link
  printed by the CLI. You can also paste it into **Settings → Environments →
  Server or faster PC** on the public website and choose **Open control
  center**. This opens the
  embedded Seed Seeker web app hosted by the CLI. Only the person controlling
  the host needs this link.
- **Contribute this browser’s CPU** from **Settings → Environments → Help it
  from here** by entering `127.0.0.1:46003` and choosing **Start helping**. Allow
  local network access when prompted. This optional helper uses the public
  website’s browser engine. Use the CLI’s **Help** panel on a second machine
  to contribute its native CPU workers and GPU instead.
- **Use Tailscale Serve** as an alternative to forwarding the helper port.
  With the native cluster listening on loopback or all interfaces, run
  `tailscale serve http://127.0.0.1:46003` on the host. Enter the resulting
  `https://machine.tailnet.ts.net` address in the same place.
  Keep the service private to your tailnet. Do not use Funnel.

Use matching versions of the public web app and native engine. HTTPS pages
can’t reliably open plain WebSockets to LAN IPs. The public site accepts
the SSH loopback and Tailscale Serve routes above. The native **Help**
panel can use LAN or Tailnet addresses directly.

If port 46003 is busy on either machine, use `--cluster 46005` and
`-L 46005:127.0.0.1:46005` together. Enter `127.0.0.1:46005` on the
website. With a custom port, Tailnet helpers may need to enter the address
manually. For local use, `--cluster 0` chooses a free port.

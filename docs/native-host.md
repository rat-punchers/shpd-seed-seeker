# Host the native CLI over SSH

SSH into the machine that will do the work and run

```sh
seed-seeker serve
```

Use ↑ and ↓ to highlight an option, Enter to select, or Esc to cancel.
Leave SSH connected while working. Ctrl+C stops the process.

## Where will you start the search?

**On your phone or Mac in the Seed Seeker app**

1. On the phone or Mac, choose **Environments → Control → Start hosting**.
   Leave the app running. The helper count starts at zero.
2. In the server terminal, select **Help** followed by that device’s name.
   If it is missing, choose **Refresh list** or **Help by entering a host
   address** and paste the address shown by the app. Use its Tailscale IPv4
   with the same port when away from the LAN.
3. When the server appears under **Helpers**, start a search in the app’s
   main window. Results appear there. Turn off **Scan on this device** if
   only the server should work. Native helpers contribute CPU workers.

**In a browser, using the server’s native engine**

1. Select **Host searches here** for LAN and Tailnet helpers, or **Search
   solo or use Community** for local searches, volunteering or public rooms.
2. Open the private **LAN** link on the same trusted network, **Tailnet**
   over Tailscale, or **Local** on the server itself. Open the entire link,
   including the part after `#`. Anyone with the link can control the host.
3. Set your filters and start the search in the browser. To change roles,
   stop the search and choose **Stop hosting** or **Stop helping** first.

The browser needs no installation, WebAssembly or WebGPU. The host runs the
native x86-64 or ARM64 engine with automatic Metal or Vulkan screening for
eligible searches and CPU fallback. Add `--workers 4` to limit CPU use or
`--no-gpu` to disable screening.

## Direct commands and network access

- `seed-seeker serve --non-interactive` skips the menu. This is automatic
  without a terminal. Use `ssh -t` to get the menu from a single SSH command.
- `seed-seeker --cluster-worker -i` opens just the device picker, without a web
  server. For a known host, use `seed-seeker --cluster-worker --host
  192.168.1.5:46003 --name Server --workers 4`. Replace the example address.
- Automatic setup binds the web controls on port 46004 on loopback and
  detected LAN and Tailscale IPv4 addresses. Restart after changing networks.
  Hosting starts a separate helper hub on port 46003 when a private interface
  is available. If that port is busy, the CLI warns and continues without
  helpers. Helpers receive the search query. Use `--no-cluster` to skip the hub.
- `--local` restricts web access to loopback. `--host IP` binds one address,
  `--lan` explicitly binds all IPv4 interfaces, including any public ones.
  These three options leave the helper hub off unless you add `--cluster`.
  Change the web port with `--port`. A port of 0 picks a free port.
  Guided setup also picks a free web port when the default is busy.
- Direct access uses plain HTTP. Use only trusted networks. For an SSH
  tunnel with no LAN listeners, run this from your laptop and open the
  **Local** link. The private link changes on every start.

```sh
ssh -t -o ExitOnForwardFailure=yes -L 46004:127.0.0.1:46004 user@box seed-seeker serve --local --non-interactive
```

All connected browsers share one in-memory search. Pick items and a floor
limit, or load a CLI query under **Edit query JSON** for all filters.
Close the browser and reopen the link to check progress. Select a match for
its floor report or save results before starting another search or stopping
the host. The search stops at 1,024 matches.

From a source checkout with Rust installed, build and start the host in one command:

```sh
cargo run --release -p shpd-seedfinder-cli -- serve
```

## Environments

The browser controls the machine running the CLI. Start with a local search,
or expand **Environments** and choose a role before launching a search.

- **Control** starts a discoverable LAN and Tailnet cluster on port 46003.
  Keep `0.0.0.0` to accept private peers on all IPv4 interfaces or enter the host’s LAN or
  Tailscale IPv4. Apps and CLI helpers connect to the cluster address. They
  never need your private web link. You can also paste the private controller
  link from an external cluster to take over its searches.
- **Help** discovers nearby hosts or accepts an address, HTTPS origin or
  room invitation. Choose a name and CPU limit for this machine.
- **Community** lists public rooms, offers guest volunteering for Seed Guild,
  and lets you create an invite-only or public room. These features contact
  the production relay and require a compatible Seed Seeker version. Set
  `SEED_SEEKER_CLOUD_ORIGIN` on the CLI to use another compatible relay.
  Share only the helper invitation. Helpers receive the search query.
  Public listings include progress and up to three recent seed codes per
  update. Published codes can remain visible after closing the room.

Controllers can change helper worker counts, disable or remove helpers, and
turn off local work to search exclusively on helpers. Stop the active search
before switching roles. Closing the browser leaves the CLI running, including
any volunteering. Use **Stop helping** or stop the process to end it.

For an SSH-only setup, keep the browser on loopback and start hosting from
**Control**. Only the cluster needs a reachable private address. Discovery
depends on the host network. If discovery fails, enter the private address
and port directly.

## Connect from the public website

To start the control center and a discoverable LAN and Tailnet cluster,
and forward both ports to your laptop, use this single command:

```sh
ssh -t -o ExitOnForwardFailure=yes -L 46004:127.0.0.1:46004 -L 46003:127.0.0.1:46003 user@box seed-seeker serve --local --cluster --non-interactive
```

- **Run searches on the remote CPU or GPU** by opening the private link
  printed by the CLI. You can also paste it into **Community → LAN & Tailnet**
  on the public website and choose **Open control center**. This opens the
  embedded native UI. Only the person controlling the host needs this link.
- **Contribute this browser’s CPU** from **Community → LAN & Tailnet** by
  entering `127.0.0.1:46003` and choosing **Help this cluster**. Allow
  local network access when prompted. This optional helper uses the public
  website’s browser engine. Use the CLI’s **Help** panel on a second machine
  to contribute native CPU workers instead.
- **Use Tailscale Serve** as an alternative to forwarding the helper port.
  With the native cluster listening on loopback or all interfaces, run
  `tailscale serve http://127.0.0.1:46003` on the host. Enter the resulting
  `https://machine.tailnet.ts.net` address in the site’s LAN & Tailnet panel.
  Keep the service private to your tailnet. Do not use Funnel.

Use matching versions of the public web app and native engine. HTTPS pages
can’t reliably open plain WebSockets to LAN IPs. The public site accepts
the SSH loopback and Tailscale Serve routes above. The native **Help**
panel can use LAN or Tailnet addresses directly.

If port 46003 is busy on either machine, use `--cluster 46005` and
`-L 46005:127.0.0.1:46005` together. Enter `127.0.0.1:46005` on the
website. With a custom port, Tailnet helpers may need to enter the address
manually. For local use, `--cluster 0` chooses a free port.

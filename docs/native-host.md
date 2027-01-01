# Host the native CLI over SSH

With the CLI installed on the remote machine, run this on your laptop:

```sh
ssh -t -o ExitOnForwardFailure=yes -L 46004:127.0.0.1:46004 user@box seed-seeker serve
```

Open the private link printed in the terminal. Leave SSH connected and press
Ctrl+C to stop. The browser needs no installation, WebAssembly or WebGPU.
The CLI embeds a compact search and scout interface. The host runs the native
x86-64 or ARM64 engine with automatic Metal or Vulkan screening for eligible
queries and CPU fallback. Add `--workers 4` to limit CPU use or `--no-gpu`
to disable screening.

On the host itself run `seed-seeker serve` (loopback only), or
`seed-seeker serve --lan` for direct access on a **trusted LAN**.
You can also bind a specific IP with `--host IP` and change the port with `--port`.
Direct access uses plain HTTP. Keep the link private and use SSH across
untrusted networks. A new link is generated each time the host starts.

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
  Keep `0.0.0.0` for all private IPv4 interfaces or enter the host’s LAN or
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
ssh -t -o ExitOnForwardFailure=yes -L 46004:127.0.0.1:46004 -L 46003:127.0.0.1:46003 user@box seed-seeker serve --cluster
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

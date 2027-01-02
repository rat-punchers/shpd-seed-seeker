# Cluster protocol v1

A cluster host authenticates a single controller and accepts any number of
helpers on a private LAN or Tailnet (bounded by the 512 KiB roster frame). Find
in the controlling native app, CLI or browser assigns the work. Each helper
opens one outbound connection; no helper opens a port or accepts executable
code.

Three compatible hosts implement protocol v1:

- **Embedded Rust hub** (`shpd-seedfinder-cluster`) — runs directly inside
  native app controllers (desktop and mobile: macOS, Linux, Windows, Android,
  iOS) and `seed-seeker --cluster-controller --host <IPv4> [--port <PORT>] --items <FILE>`.
  Binds `0.0.0.0` (wildcard LAN & Tailnet) or a single private IPv4 (`127/8`,
  `10/8`, `172.16/12`, `192.168/16`, `100.64/10`), rejects public peer IPs on
  accept, validates `Host`/`Origin` and engine/version headers, broadcasts UDP
  discovery beacons on port `46003`, serves `GET /cluster/info`, keeps the
  controller credential private in memory, and accepts native clients matching
  `native/<version>/<SHPD_VERSION>`. The [native web host](native-host.md)
  can start the same hub with `seed-seeker serve --cluster`. Browser helpers
  from the production origin can join through a loopback SSH forward or
  Tailscale Serve proxy. Only helper join and resume are allowed through
  this exception. The public browser sends the matching native version ID
  to this hub. The CLI control center runs its own searches natively.
- **Optional Bun web host** (`web/scripts/cluster/`) — serves the browser UI
  and coordinates browser controllers/helpers or mixed browser + native
  clusters. Defaults to `0.0.0.0:46003` with the same private-IPv4 peer check,
  UDP beacon, and `GET /cluster/info`, and accepts both browser (WASM SHA-256)
  and native engine identifiers.
- **Cloudflare Durable Objects relay** (`web/worker/`) — serves multi-room
  WSS clusters on the public website (`POST /cluster/rooms`,
  `GET /cluster/socket?room=<24-char-id>`, `GET /cluster/lobby`) using
  WebSocket Hibernation and SQLite Durable Objects (`ClusterRoom` and
  `ClusterLobby`). Supports reusable community/private room links (optionally
  listed in the `/community` public lobby) and accepts both browser WASM and
  native engine identifiers.

## Discovery

1. **LAN UDP discovery (port `46003`)**:
   - Hosts bound to a non-loopback address on a non-ephemeral port listen on
     UDP `46003`, broadcast an `announce` packet every 2 seconds while a
     controller is online, and reply to `{"type":"discover","version":1}`
     probes from private IPv4 peers:
     `{"type":"announce","version":1,"name":"<label>","engine":"...","nativeEngine":"...","port":46003,"peers":0}`.
   - Helpers send `discover` to `255.255.255.255:46003` and `127.0.0.1:46003`
     over a ~350 ms window and build `http://<src_ip>:<port>` from each
     responder's source IP and announced port.
2. **Tailnet HTTP discovery (`GET /cluster/info`)**:
   - Both LAN hubs answer plain HTTP `GET /cluster/info` with:
     `{"version":1,"name":"<label>","engine":"...","nativeEngine":"...","port":46003,"peers":0,"online":true}`.
   - Desktop and CLI helpers enumerate online `100.64.0.0/10` peers via
     `tailscale status --json` and probe `GET /cluster/info` on port `46003`
     in parallel.

## Native frontend contract

Every native client uses the same process-wide controller and helper in
`shpd-seedfinder-cluster`. Normal UI calls return immediately (except
`discover`, which performs a ~350 ms network probe and should be called on a
background thread). Network and engine work happens on background threads.
Choose one role at a time. Never save or log an external `#host=` controller
link; preview only its origin before connecting.

| Platform | API |
| --- | --- |
| Rust | `shpd_seedfinder_cluster::command(request: &[u8]) -> Vec<u8>` |
| Apple and Windows | `int32_t seedfinder_cluster(const uint8_t *request, size_t len, uint8_t **out_packet, size_t *out_len)` returns 0 on success. Free via `seedfinder_buffer_free`. |
| Android | `JniBindings.cluster(request: ByteArray): ByteArray` |

Each call accepts one UTF-8 JSON object.

### Host discovery & address suggestion

- `{"type":"discover"}` probes LAN (UDP `46003`) and Tailnet (`tailscale status
  --json` + `GET /cluster/info`) and returns:
  `{"hosts":[{"name":"Desk","origin":"http://192.168.1.20:46003","source":"lan","peers":0,"compatible":true}]}`.
  It does not change controller or helper state.
- `{"type":"suggestHost"}` returns `{"host":"<private-ipv4>","port":46003}`
  using a non-packet route probe (falling back to `127.0.0.1`).

### Control searches

The controller lives beyond the **Environments** panel so the user can return
to Find, run a regular search and reopen the panel for live controls. On
mobile, disconnect on genuine app backgrounding, not on panel dismissal,
rotation or temporary inactivity. On desktop, shutdown on process exit.
Attaching a controller applies to the next search started here; existing local
searches are unaffected. Disconnecting stops any embedded hub and cancels a
distributed run. Only one controller can own a host; opening an external
private `#host=` link displaces the previous controller. Automatic retries only
resume the current owner.

- `{"type":"host","host":"0.0.0.0","port":46003,"name":"Desk"}` to start the
  embedded Rust hub and connect in memory (`host`, `port`, and `name` are all
  optional; omitted/empty `host` defaults to `0.0.0.0`, omitted `port` defaults
  to `46003`). Returns a controller snapshot with `"hosting": true` and a
  reachable `origin`.
- `{"type":"control","link":"http://<address>:46003/#host=<token>"}` to
  connect to an external Bun host (`"hosting": false`).
- `{"type":"controller"}` to read status on open and poll once per second.
- `{"type":"local","enabled":false}` to let helpers handle all scans.
- `{"type":"configure","id":"…","name":"Desk","workers":1,"enabled":true}`
  to update any helper, including offline ones. Send only the edited fields.
- `{"type":"forget","id":"…"}` to remove a helper.
- `{"type":"disconnect"}` to stop controlling (and stop any embedded hub) and
  forget any external host link.

All controller commands return this snapshot:

```json
{
  "state":"online", "hosting":true, "origin":"http://192.168.1.20:46003", "error":null,
  "local":true, "searching":true, "waiting":false,
  "tested":1500, "matches":3, "rate":420.5,
  "localTested":500, "localMatches":1, "localRate":120.5,
  "peers":[{"id":"…","kind":"native","name":"Desk","workers":1,"capacity":2,
    "enabled":true,"online":true,"active":1,"tested":1000,"matches":2,"rate":300.0,"error":null}]
}
```

`state` is `idle`, `connecting`, `online`, `reconnecting` or `error`. Only
`idle` and `error` allow a new connection, starting a host, or changing role.
`hosting` is `true` when running the embedded Rust hub and `false` when
connected to an external host or idle. `origin`, `error`, and peer `error` can
be null. While `online`, top-level `error` can carry a local-worker error.
`kind` is `browser`, `native` or `headless`. Helper IDs are opaque. Counts are
nonnegative 64-bit integers. Rate is in seeds/s. `waiting` indicates a run that
needs an enabled worker.

When `local` is `true`, native **app** controllers preserve local GPU Stage-A
screening alongside local CPU workers, and keep the local GPU idle when
`local` is `false`. CLI `--cluster-controller` runs CPU workers only.

### Help another controller

On desktop and iOS, the UI owns the helper for the lifetime of its
**Environments** panel and stops helping on dismissal, on exit, and on iOS
backgrounding. On Android, the application owns the helper and keeps it running
under a `specialUse` foreground service (`HelperService`) with an ongoing
notification and **Stop** action so helping continues with the screen locked
(and keeps reconnecting across temporary drops) until the user stops it or the
controller removes it or restarts its session. Pick one worker by
default and offer up to the available logical CPU count (at most 1,024). The
device name must be 1–40 UTF-16 code units after trimming.

Helpers, including Seed Guild volunteers, screen seeds on the GPU under the
same rules as a local search: only while the device's GPU setting is on and
only for queries it speeds up. CPU workers check every surviving seed and scan
alone while the GPU is starting, switched off, failed or no faster. Matches and
confirmed prefixes are the same either way.

- `{"type":"join","address":"192.168.1.20:46003","name":"Desk","capacity":1}`
  (`address` accepts `IPv4`, `IPv4:port`, `http://<private-ipv4>[:port][/join]`,
  `https://<host>[:port][/join]`, or a cloud room link
  `https://<host>/join?room=<24-char-id>#join=<32-char-token>`; `"link"` is
  accepted as an alias).
- `{"type":"status"}` to poll, typically once per second while connected.
- `{"type":"leave"}` to cancel and disconnect.
- `{"type":"shutdown"}` on desktop process exit to allow up to 250 ms for a
  pending leave to reach the host. This also disconnects a controller and stops
  any embedded hub.

Each returns a UTF-8 JSON snapshot:

```json
{"state":"searching","name":"Desk","workers":1,"capacity":2,"active":1,"tested":500,"matches":3,"rate":250.5,"error":null}
```

`state` is `idle`, `connecting`, `ready`, `searching`, `disabled`,
`reconnecting`, or `error`. Only `idle` and `error` allow joining.

### Volunteer for Seed Guild

Native frontends and `seed-seeker serve` share the process-wide Seed Guild pool
volunteer lifecycle, mutually exclusive with room helping and controlling. An
optional local-time `schedule` automatically pauses and disconnects outside the
configured days and `HH:MM` window (including overnight wrap-around such as
`22:00`–`06:00`) and reconnects when the window opens while the app is running.

- `{"type":"guildStart","workers":2,"origin":"https://seedseeker.nerdcoder.xyz","schedule":{"enabled":true,"days":["mon","tue","wed","thu","fri"],"start":"22:00","end":"06:00"}}`
  (`origin` and `schedule` are optional; omitted `origin` defaults to
  `https://seedseeker.nerdcoder.xyz`).
- `{"type":"guildConfigure","workers":2,"schedule":{…}}` updates worker count
  and/or schedule live without restarting the volunteer session.
- `{"type":"guildStatus"}` polls the current snapshot without blocking.
- `{"type":"guildStop"}` cancels work and disconnects.

The pool quarantines a volunteer for an hour when any packet, with or without
matches, is completed at more than 5M seeds/s of wall-clock time. Volunteers
delay a packet's result to stay at or below 4M seeds/s, so that is the most one
native volunteer contributes however fast its CPU and GPU are.

Each returns a UTF-8 JSON snapshot (omitting match counts because pool packets
include hidden test packets):

```json
{
  "state":"scheduled", "origin":"https://seedseeker.nerdcoder.xyz",
  "workers":2, "volunteers":0, "searches":0, "tested":0, "packets":0, "rate":0.0,
  "schedule":{"enabled":true,"days":["mon","tue","wed","thu","fri"],"start":"22:00","end":"06:00"},
  "nextWindow":"22:00", "error":null
}
```

`state` is `idle`, `scheduled`, `connecting`, `standby`, `working`,
`reconnecting`, or `error`. `nextWindow` is populated while `state` is
`scheduled` (e.g. `"22:00"` or `"Mon 22:00"`).

## WebSocket messages

The shared TypeScript definitions in
[protocol.ts](../web/src/features/environments/protocol.ts) define the wire
format. Connect at the host origin with path `/cluster/socket` (preserving an
optional `?room=<24-char-id>` query parameter on multi-room relays), using WS
for HTTP and WSS for HTTPS. Never send the fragment in a URL request. Messages
are UTF-8 JSON text, except for a literal `ping` every five seconds that
requires a literal `pong`. Drop the connection after 20 seconds without a
heartbeat. Limit frames to 512 KiB.

1. Send `hello` with `version: 1`, `engine`, and credentials:
   - **Helper join**: `role: "join"`, `device: {name, capacity, kind}`, plus
     optional `token` (omitted on open LAN/Tailnet hubs; required on cloud
     rooms) and optional `proof` (cloud leaderboard attribution). Accepted
     whenever a controller is online and the version and engine match. Native
     clients use `kind: "native"` and `engine: "native/<version>/<SHPD_VERSION>"`.
     Browser clients use the SHA-256 of the built WASM.
   - **Helper resume**: `role: "resume"`, `token` (the 32-char session token
     returned by `paired`). Preserves peer ID and controller settings across
     transient disconnects.
   - **Controller host**: `role: "host"`, private `token`, and fresh 32-hex
     `generation` on explicit open (or `resume: true` + `token: generation` on
     reconnect). A stale generation gets 4002 even when the replacement is
     offline.
2. `paired` returns the helper's `peer` and a fresh session token for `resume`.
   `settings` replaces the peer. Never exceed the original CPU limit.
3. `scan` assigns one slot a distinct negative safe integer `job`, a query
   string `queryJson` and a half-open `range: {startSeed, endSeedExclusive}`.
   Send `progress` with that job, contiguous absolute `from` and `to` and all
   matches in that prefix, ascending by value. Preserve `selectedTrinket`
   including explicit null. The final prefix ends at `endSeedExclusive`.
   A controller removes a helper that confirms at least 4,096 seeds of a lease
   without a match at more than 5M seeds/s, counted from when it assigned the
   lease. Native helpers therefore hold such reports back to stay at or below
   4M seeds/s per lease. Reports that contain a match are sent at once.
   On failure send `failed` with the job. A `stop` cancels the specified
   zero-based slot, or all slots if omitted. Between controller and hub,
   commands are wrapped in `{type: "send", id, command}` and helper reports
   arrive in `{type: "report", id, report}`.
4. Drop assignments on disconnect. Never retry a report. The controller
   reissues unconfirmed tails under fresh job IDs. Retry transient disconnects
   (including close code `4000`, indicating backpressure/overload) with
   backoff. Codes 4001–4004 end the session. Send `leave` when stopping.

## Optional cloud community messages

A controller enables a reusable invitation with a `community` message.
`listed: true` opts into public discovery. While listed, the browser sends
a bounded `summary` when a scan starts, roughly every 30 seconds during
the run and when it pauses or finishes. Its `tested`, `matches` and `seeds`
cover only new progress committed during this listing. The room checks the
summary fields and discards extra keys. A summary cannot enable a listing.
Helpers receive the full query through their normal assignments.

A browser helper may include `proof` on cloud `join` or `resume` handshakes.
It is a private bearer value for score attribution. The browser generates
a random 16-byte secret. Hash the UTF-8 string `seed-seeker:helper:` followed
by the lowercase hex secret with SHA-256 and encode the result as lowercase
hex to obtain the proof. The recovery code is the hex secret plus the first
four hex digits of the proof, displayed in groups of six. The relay hashes
the proof string again and takes 16 hex digits as the public ID. Neither the
code nor the proof belongs in a listing, roster, URL, log or room snapshot.

The room credits contiguous prefixes of active assignments forwarded to the
controller for linked helpers while listed. It batches totals in memory until
the next listing update. Assignment and report frames do not write to storage.
A restart or failed update can lose pending credit. The controller verifies
matches locally. Public summaries and scores are cooperative estimates.

`GET /cluster/lobby` retains the original compact `searches` response.
`GET /cluster/lobby?view=community` adds optional summaries to those listings,
plus `finds`, `history`, `leaders` and the server timestamp `now` in milliseconds.
The lobby keeps at most 100 rooms, expires stale listings after five minutes
and samples one-minute speed peaks for the last hour. The leaderboard stores
all-time contributor totals and returns the top 50 across all game versions.

The lobby archives each published code once per public run in SQLite, without
room IDs or join tokens. It returns up to 30 discoveries in reverse publication
order. If `before` is present, append `&before=<value>` to get the next page.
Discovery IDs are stable within `shpdVersion`, the exact Shattered Pixel
Dungeon version. Changing it clears the archive and live listings, even for
a patch such as 4.0.4 to 4.0.5. Seed Seeker releases and engine rebuilds
that target the same game version keep the archive. The lobby accepts finds
only from rooms whose creation manifest matches the current game version.
Clients discard older pages on a version change before showing new finds.

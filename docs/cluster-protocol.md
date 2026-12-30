# Cluster protocol v1

A cluster host authenticates a single controller and any number of helpers
(bounded by the 512 KiB roster frame) and routes messages. Find in the controlling native app, CLI or browser assigns
the work. Each helper opens one outbound connection; no helper opens a port or
accepts executable code.

Two compatible hosts implement protocol v1:

- **Embedded Rust hub** (`shpd-seedfinder-cluster`) — runs directly inside
  native app controllers (desktop and mobile: macOS, Linux, Windows, Android,
  iOS) and `seed-seeker --cluster-controller [--host <IPv4> [--port <PORT>]] --items <FILE>`
  (when `--host <IPv4>` is supplied).
  Binds only private IPv4 (`127/8`, `10/8`, `172.16/12`, `192.168/16`,
  `100.64/10`), refuses `0.0.0.0` and public IPs, validates `Host`/`Origin`,
  keeps the controller credential private in memory, and accepts native
  clients matching `native/<version>/<SHPD_VERSION>`.
- **Optional Bun web host** (`web/scripts/cluster/`) — serves the browser UI
  and coordinates browser controllers/helpers or mixed browser + native
  clusters. Accepts both browser (WASM SHA-256) and native engine identifiers.

## Native frontend contract

Every native client uses the same process-wide controller and helper in
`shpd-seedfinder-cluster`. Normal UI calls return immediately. Network and
engine work happens on background threads. Choose one role at a time. Never
save or log a link. Preview only its origin before connecting.

| Platform | API |
| --- | --- |
| Rust | `shpd_seedfinder_cluster::command(request: &[u8]) -> Vec<u8>` |
| Apple and Windows | `int32_t seedfinder_cluster(const uint8_t *request, size_t len, uint8_t **out_packet, size_t *out_len)` returns 0 on success. Free via `seedfinder_buffer_free`. |
| Android | `JniBindings.cluster(request: ByteArray): ByteArray` |

Each call accepts one UTF-8 JSON object.

### Host discovery

- `{"type":"suggestHost"}` returns `{"host":"<private-ipv4>","port":46003}`
  using a non-packet route probe (falling back to `127.0.0.1`). It does not
  change controller or helper state.

### Control searches

The controller lives beyond the **Environments** panel so the user can return
to Find, run a regular search and reopen the panel for live controls. On
mobile, disconnect on genuine app backgrounding, not on panel dismissal,
rotation or temporary inactivity. On desktop, shutdown on process exit.
Attaching a controller applies to the next search started here; existing local
searches are unaffected. Disconnecting stops any embedded hub and cancels a
distributed run. Only one controller can own a host; opening an external
private link displaces the previous controller. Automatic retries only resume
the current owner.

- `{"type":"host","host":"192.168.1.20","port":46003}` to start the embedded
  Rust hub and connect in memory (`host` and `port` are both optional; omitted
  or empty `host` defaults to `127.0.0.1`, omitted `port` defaults to `46003`).
  Returns a controller snapshot with `"hosting": true`.
- `{"type":"control","link":"http://<address>:46003/#host=<token>"}` to
  connect to an external host (`"hosting": false`)
- `{"type":"controller"}` to read status on open and poll once per second
- `{"type":"invite"}` to issue a one-time link, then copy it once available
- `{"type":"revoke"}` to invalidate the outstanding invitation
- `{"type":"local","enabled":false}` to let helpers handle all scans
- `{"type":"configure","id":"…","name":"Desk","workers":1,"enabled":true}`
  to update any helper, including offline ones. Send the settings you edited.
  The host applies them in order and preserves any omitted settings.
- `{"type":"forget","id":"…"}` to unpair a helper
- `{"type":"disconnect"}` to stop controlling (and stop any embedded hub) and
  forget the host link

All the above commands return this controller snapshot. Commands that use the
network return before the server replies. Poll for the updated state.

```json
{
  "state":"online", "hosting":true, "origin":"http://192.168.1.20:46003", "error":null,
  "local":true, "searching":true, "waiting":false,
  "tested":1500, "matches":3, "rate":420.5,
  "localTested":500, "localMatches":1, "localRate":120.5,
  "invite":{"link":"http://192.168.1.20:46003/join#join=<token>","expiresAt":1893456000000},
  "peers":[{"id":"…","kind":"native","name":"Desk","workers":1,"capacity":2,
    "enabled":true,"online":true,"active":1,"tested":1000,"matches":2,"rate":300.0,"error":null}]
}
```

`state` is `idle`, `connecting`, `online`, `reconnecting` or `error`. Only
idle and error allow a new connection, starting a host, or changing role.
`hosting` is `true` when running the embedded Rust hub and `false` when
connected to an external host or idle. `origin`, `error`, `invite` and peer
`error` can be null. While `online`, top-level `error` can also carry a
local-worker error (cleared when local scans are disabled or on search
finish). Invitations expire after five minutes (Unix milliseconds), on use,
revocation or controller disconnection. `kind` is `browser`, `native` or
`headless` (accepted protocol value). Helper IDs are opaque. Counts are
nonnegative 64-bit integers. Rate is in seeds/s. Metrics cover the current or
last run. `waiting` indicates a run that needs an enabled worker.

When `local` is `true`, native **app** controllers preserve local GPU Stage-A
screening (using the device's GPU setting) alongside local CPU workers taken
from normal search settings, and keep the local GPU idle when `local` is
`false`. CLI `--cluster-controller` and all helpers run CPU workers only. The
normal results, progress, stop and resume APIs still apply.

### Help another controller

The UI owns the helper for the lifetime of its **Environments** panel.
Stop helping on dismissal, on exit and on mobile backgrounding.
Pick one worker by default and offer up to the available logical CPU count
(at most 1,024). The device name must be 1–40 UTF-16 code units
after trimming.

- `{"type":"join","link":"http://<address>:46003/join#join=<token>","name":"Desk","capacity":1}`
- `{"type":"status"}` to poll, typically once per second while connected
- `{"type":"leave"}` to cancel and forget the helper credential
- `{"type":"shutdown"}` on desktop process exit to allow up to 250 ms for
  a pending leave to reach the host. This also disconnects a controller and
  stops any embedded hub.

Each returns a UTF-8 JSON snapshot with all these keys.

```json
{"state":"searching","name":"Desk","workers":1,"capacity":2,"active":1,"tested":500,"matches":3,"rate":250.5,"error":null}
```

`state` is one of `idle`, `connecting`, `ready`, `searching`, `disabled`,
`reconnecting` and `error`. Only idle and error allow joining. `error` is
either null or user-facing text. Name is a string. Worker counts are
nonnegative integers. Tested and matches are cumulative 64-bit counts for this
pairing and rate is a nonnegative number in seeds per second. Renaming,
disabling and changing the worker count within the approved capacity are
controller actions. Display the current values from status.

## WebSocket messages

The shared TypeScript definitions in
[protocol.ts](../web/src/features/environments/protocol.ts) define the
wire format. Connect at the origin of the pairing URL, with path
`/cluster/socket`, using WS for HTTP and WSS for HTTPS. Never send the
fragment in a URL request. Messages are UTF-8 JSON text, except for a
literal `ping` every five seconds that requires a literal `pong`. Drop the
connection after 20 seconds without a heartbeat. Limit frames to 512 KiB.

1. Send `hello` with `version: 1`, `role: "join"`, invitation `token`,
   `device: {name, capacity, kind}` and `engine`. Native clients use
   `kind: "native"` and `engine: "native/<version>/<SHPD_VERSION>"`. Browser
   clients use the SHA-256 of the built WASM. The embedded Rust hub accepts
   only native clients matching its `native/<version>/<SHPD_VERSION>` string;
   the optional Bun web host accepts both browser (WASM hash) and native
   engine strings. Controllers use `role: "host"` and their own engine
   identifier.
   - On an explicit open, send the private link `token` and a fresh
     `generation` (16 cryptographically random bytes as 32 hex digits). The
     host replaces its previous generation and sends a `roster`. (The embedded
     Rust hub keeps the controller token in memory.)
   - On every retry, even after a lost first roster, send `resume: true`
     and the generation as `token`. Omit `generation`. A stale generation
     gets 4002 even when the replacement is offline. Never fall back to the
     private link. Keep this credential in memory on native clients. Browser
     tabs keep only the generation in `sessionStorage` for reloads.
2. `paired` returns the helper's `peer` and a fresh token. Resume with
   `hello`, `role: "resume"`, that token and the same version and engine.
   `settings` replaces the peer. Never exceed the original CPU limit.
3. `scan` assigns one slot a distinct negative safe integer `job`, a query
   string `queryJson` and a half-open `range: {startSeed, endSeedExclusive}`.
   Send `progress` with that job, contiguous absolute `from` and `to` and all
   matches in that prefix, ascending by value. Preserve `selectedTrinket`
   including explicit null. The final prefix ends at `endSeedExclusive`.
   On failure send `failed` with the job. A `stop` cancels the specified
   zero-based slot, or all slots if omitted. Between controller and hub,
   commands are wrapped in `{type: "send", id, command}`, helper reports
   arrive in `{type: "report", id, report}`, and invitation updates arrive
   in `{type: "invitation", invite}` (`{token, expiresAt}` or `null`).
4. Drop assignments on disconnect. Never retry a report. The controller
   reissues unconfirmed tails under fresh job IDs. Retry transient disconnects
   (including close code `4000`, indicating backpressure/overload) with
   backoff. Codes 4001–4004 end the pairing. Send `leave` when stopping.

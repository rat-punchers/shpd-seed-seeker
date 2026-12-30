import { createHash } from 'node:crypto'
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { file, Glob, type ServerWebSocket, serve } from 'bun'
import { SHPD_VERSION } from '../../src/engine/constants'
import {
  HEARTBEAT_MS,
  JOIN_PATH,
  MAX_FRAME_BYTES,
  SOCKET_PATH,
  TIMEOUT_MS,
} from '../../src/features/environments/protocol'
import { privateAddress } from './address'
import { Hub } from './hub'

declare const __CLUSTER_WORKSPACE_VERSION__: string | undefined

const MAX_PENDING = 16
const HANDSHAKE_MS = 5_000
const CLOSE_GRACE_MS = 250

interface ClientData {
  last: number
  hello: boolean
  failedAt?: number
}

export interface HostOptions {
  host: string
  port: number
  origin?: string
}

/** Reads the workspace version injected by pack.ts, or Cargo.toml in dev. */
export function workspaceVersion() {
  if (typeof __CLUSTER_WORKSPACE_VERSION__ === 'string')
    return __CLUSTER_WORKSPACE_VERSION__
  const manifest = readFileSync(
    join(import.meta.dir, '../../../Cargo.toml'),
    'utf8'
  )
  const section = manifest.match(
    /\[workspace\.package\]([\s\S]*?)(?:\r?\n\[|$)/
  )?.[1]
  const version = section?.match(/^\s*version\s*=\s*"([^"]+)"/m)?.[1]
  if (!version) throw new Error('Missing workspace version in Cargo.toml.')
  return version
}

function matchesHost(header: string | null, address: URL) {
  if (!header) return false
  const normalized = header.toLowerCase()
  const defaultPort = address.protocol === 'https:' ? ':443' : ':80'
  const stripped =
    !address.port && normalized.endsWith(defaultPort)
      ? normalized.slice(0, -defaultPort.length)
      : normalized
  return stripped === address.host.toLowerCase()
}

/** Archive entries and HTTP paths use relative names with forward slashes. */
export function assetPaths(paths: Iterable<string>) {
  const assets = new Set<string>()
  for (const path of paths) {
    const name = path.replaceAll('\\', '/')
    if (
      name
        .split('/')
        .some((part) => !part || part.startsWith('.') || part.includes(':'))
    )
      continue
    assets.add(name)
  }
  return assets
}

/** Only the static build belongs in the archive or the HTTP asset list. */
export async function webBuild() {
  const source = import.meta.path.endsWith('.ts')
  const dist = join(import.meta.dir, source ? '../../dist' : 'dist')
  const missing = source
    ? 'Build the web app first with bun run build:wasm and bun run build.'
    : 'Missing web assets. Extract the entire host archive and keep dist beside host.js.'
  if (!existsSync(dist)) throw new Error(missing)
  const assets = assetPaths(
    new Glob('**/*').scanSync({ cwd: dist, onlyFiles: true })
  )
  const wasm = [...assets].find((name) =>
    /^assets\/seedfinder_bg-[\w-]+\.wasm$/.test(name)
  )
  if (!wasm || !assets.has('index.html') || !assets.has('_headers'))
    throw new Error(missing)
  const headers = await file(join(dist, '_headers')).text()
  const csp = headers.match(/Content-Security-Policy: (.+)/)?.[1]?.trim()
  if (!csp) throw new Error(`Missing web build CSP. ${missing}`)
  return { dist, assets, wasm, csp }
}

export async function startServer({ host, port, origin }: HostOptions) {
  if (
    !privateAddress(host) ||
    !Number.isInteger(port) ||
    port < 0 ||
    port > 65535
  )
    throw new Error(
      'Choose a LAN, loopback or tailnet IPv4 address and a valid port.'
    )
  if (
    origin !== undefined &&
    (host !== '127.0.0.1' ||
      !origin.startsWith('https://') ||
      !URL.canParse(origin) ||
      new URL(origin).origin !== origin)
  )
    throw new Error(
      '--origin requires a loopback bind and a bare HTTPS origin.'
    )
  const { dist, assets, wasm, csp } = await webBuild()
  const engine = createHash('sha256')
    .update(await file(join(dist, wasm)).bytes())
    .digest('hex')
  const hub = new Hub(engine, `native/${workspaceVersion()}/${SHPD_VERSION}`)
  const pending = new Set<ServerWebSocket<ClientData>>()
  const active = new Set<ServerWebSocket<ClientData>>()
  const evict = (ws: ServerWebSocket<ClientData>) => {
    hub.leave(ws)
    active.delete(ws)
    ws.data.hello = false
    ws.data.failedAt = Date.now()
    pending.add(ws)
  }
  const server = serve({
    hostname: host,
    port,
    development: false,
    async fetch(req, server) {
      const address = new URL(origin ?? server.url.origin)
      const path = new URL(req.url).pathname
      if (
        !matchesHost(req.headers.get('host'), address) ||
        req.method !== 'GET'
      )
        return new Response('Forbidden', { status: 403 })
      if (path === SOCKET_PATH) {
        const source = req.headers.get('origin')
        if (
          (source !== null && source !== address.origin) ||
          pending.size >= MAX_PENDING
        )
          return new Response('Forbidden', { status: 403 })
        if (server.upgrade(req, { data: { last: Date.now(), hello: false } }))
          return
        return new Response('WebSocket required', { status: 426 })
      }
      const asset =
        path === '/' || path === JOIN_PATH
          ? 'index.html'
          : assets.has(path.slice(1))
            ? path.slice(1)
            : `${path.slice(1)}.html`
      if (!assets.has(asset) || asset.startsWith('_'))
        return new Response('Not found', { status: 404 })
      const body = file(join(dist, asset))
      if (!asset.endsWith('.html'))
        return new Response(body, {
          headers: {
            ...(body.type ? { 'Content-Type': body.type } : {}),
            'X-Content-Type-Options': 'nosniff',
          },
        })
      // The public, static build has no cluster marker and opens no sockets.
      const html = (await body.text()).replace(
        '<head>',
        `<head><meta name="seed-cluster" content="${engine}">`
      )
      return new Response(html, {
        headers: {
          'Content-Type': 'text/html;charset=utf-8',
          'Cache-Control': 'no-store',
          'Referrer-Policy': 'no-referrer',
          'X-Content-Type-Options': 'nosniff',
          'Content-Security-Policy': csp
            .replace(/\s+https:\/\/static\.cloudflareinsights\.com\b/g, '')
            .replace(
              /connect-src [^;]+/,
              `connect-src 'self' ${address.origin.replace(/^http/, 'ws')}`
            ),
        },
      })
    },
    websocket: {
      data: {} as ClientData,
      maxPayloadLength: MAX_FRAME_BYTES,
      backpressureLimit: 2 * 1024 * 1024,
      closeOnBackpressureLimit: true,
      open(ws) {
        if (pending.size >= MAX_PENDING) {
          ws.close(4000, 'Too many pending connections')
          ws.terminate()
          return
        }
        pending.add(ws)
      },
      message(ws, text) {
        if (ws.data.failedAt !== undefined) {
          pending.delete(ws)
          ws.terminate()
          return
        }
        if (typeof text !== 'string') {
          if (ws.data.hello) evict(ws)
          else ws.data.failedAt = Date.now()
          ws.close(4001, 'Text required')
          return
        }
        if (ws.data.hello) {
          if (text === 'pong') {
            ws.data.last = Date.now()
            return
          }
          if (!hub.receive(ws, text)) evict(ws)
          return
        }
        if (hub.receive(ws, text)) {
          ws.data.hello = true
          ws.data.last = Date.now()
          pending.delete(ws)
          active.add(ws)
        } else {
          ws.data.failedAt = Date.now()
        }
      },
      close(ws) {
        pending.delete(ws)
        active.delete(ws)
        hub.leave(ws)
      },
    },
  })
  const pendingTimer = setInterval(() => {
    const now = Date.now()
    for (const ws of pending) {
      const failed =
        ws.data.failedAt !== undefined &&
        now - ws.data.failedAt >= CLOSE_GRACE_MS
      if (failed || now - ws.data.last >= HANDSHAKE_MS) {
        pending.delete(ws)
        ws.terminate()
      }
    }
  }, 500)
  const timer = setInterval(() => {
    const now = Date.now()
    for (const ws of active) {
      if (!hub.authenticated(ws) || now - ws.data.last > TIMEOUT_MS) {
        active.delete(ws)
        hub.leave(ws)
        ws.terminate()
      } else ws.send('ping')
    }
  }, HEARTBEAT_MS)
  return {
    url: `${origin ?? server.url.origin}/#host=${hub.hostToken}`,
    async stop() {
      clearInterval(pendingTimer)
      clearInterval(timer)
      await server.stop(true)
    },
  }
}

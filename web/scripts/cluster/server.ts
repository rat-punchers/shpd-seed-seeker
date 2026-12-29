import { createHash } from 'node:crypto'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { file, Glob, type ServerWebSocket, serve } from 'bun'
import manifest from '../../../Cargo.toml'
import { SHPD_VERSION } from '../../src/engine/constants'
import {
  HEARTBEAT_MS,
  JOIN_PATH,
  SOCKET_PATH,
  TIMEOUT_MS,
} from '../../src/features/environments/protocol'
import { privateAddress } from './address'
import { Hub } from './hub'

export interface HostOptions {
  host: string
  port: number
  origin?: string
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
  const csp = headers.match(/Content-Security-Policy: (.+)/)?.[1]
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
    origin &&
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
  // Bun bundles the static TOML import, so no checkout is needed at runtime.
  const hub = new Hub(
    engine,
    `native/${manifest.workspace.package.version}/${SHPD_VERSION}`
  )
  const clients = new Set<ServerWebSocket<{ last: number; hello: boolean }>>()
  const server = serve({
    hostname: host,
    port,
    development: false,
    async fetch(req, server) {
      const address = new URL(origin ?? server.url.origin)
      const path = new URL(req.url).pathname
      if (req.headers.get('host') !== address.host || req.method !== 'GET')
        return new Response('Forbidden', { status: 403 })
      if (path === SOCKET_PATH) {
        const source = req.headers.get('origin')
        if (
          (source !== null && source !== address.origin) ||
          clients.size >= 64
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
      if (!asset.endsWith('.html')) return new Response(body)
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
          'Content-Security-Policy': csp.replace(
            /connect-src [^;]+/,
            `connect-src 'self' ${address.origin.replace(/^http/, 'ws')}`
          ),
        },
      })
    },
    websocket: {
      data: {} as { last: number; hello: boolean },
      maxPayloadLength: 512 * 1024,
      backpressureLimit: 2 * 1024 * 1024,
      closeOnBackpressureLimit: true,
      open(ws) {
        clients.add(ws)
      },
      message(ws, text) {
        if (typeof text !== 'string') return ws.close(4001, 'Text required')
        if (ws.data.hello && text === 'pong') {
          ws.data.last = Date.now()
          return
        }
        hub.receive(ws, text)
        ws.data.hello = true
      },
      close(ws) {
        clients.delete(ws)
        hub.leave(ws)
      },
    },
  })
  const timer = setInterval(() => {
    for (const ws of clients) {
      const age = Date.now() - ws.data.last
      // Allow a full interval for hello, even just before a heartbeat.
      if (!ws.data.hello && age < HEARTBEAT_MS) continue
      if (!ws.data.hello || age > TIMEOUT_MS) {
        hub.leave(ws)
        ws.terminate()
      } else ws.send('ping')
    }
  }, HEARTBEAT_MS)
  return {
    url: `${origin ?? server.url.origin}/#host=${hub.hostToken}`,
    async stop() {
      clearInterval(timer)
      await server.stop(true)
    },
  }
}

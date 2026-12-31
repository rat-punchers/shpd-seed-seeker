import { createHash } from 'node:crypto'
import { hostname } from 'node:os'
import { join } from 'node:path'
import { file, type ServerWebSocket, serve } from 'bun'
import { SHPD_VERSION } from '../../src/engine/constants'
import {
  HEARTBEAT_MS,
  INFO_PATH,
  JOIN_PATH,
  MAX_FRAME_BYTES,
  SOCKET_PATH,
  TIMEOUT_MS,
  VERSION,
  validName,
} from '../../src/features/environments/protocol'
import { bindAddress, privateAddress, suggestedAddress } from './address'
import {
  assetPaths,
  matchesFixedHost,
  matchesWildcardHost,
  webBuild,
  workspaceVersion,
} from './assets'
import { startBeacon } from './discovery'
import { Hub } from './hub'

export { assetPaths, webBuild, workspaceVersion }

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
  name?: string
}

function defaultHostName(explicit?: string) {
  const candidate = explicit || hostname().split('.')[0] || ''
  return validName(candidate)
    ? candidate.normalize('NFC').trim()
    : 'Seed Seeker'
}

export async function startServer({ host, port, origin, name }: HostOptions) {
  if (!bindAddress(host) || !Number.isInteger(port) || port < 0 || port > 65535)
    throw new Error(
      'Choose a LAN, loopback or tailnet IPv4 address (or 0.0.0.0) and a valid port.'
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
  const nativeEngine = `native/${workspaceVersion()}/${SHPD_VERSION}`
  const hostName = defaultHostName(name)
  const hub = new Hub(engine, nativeEngine)
  const pending = new Set<ServerWebSocket<ClientData>>()
  const active = new Set<ServerWebSocket<ClientData>>()
  const wildcard = host === '0.0.0.0'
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
      const boundPort = server.port ?? port
      if (wildcard) {
        const peer = server.requestIP(req)?.address
        if (!peer || !privateAddress(peer))
          return new Response('Forbidden', { status: 403 })
      }
      const hostHeader = req.headers.get('host')
      const fixedAddress = wildcard
        ? undefined
        : new URL(origin ?? server.url.origin)
      const validHost = fixedAddress
        ? matchesFixedHost(hostHeader, fixedAddress)
        : matchesWildcardHost(hostHeader, boundPort)
      if (!validHost || req.method !== 'GET')
        return new Response('Forbidden', { status: 403 })
      const requestOrigin = fixedAddress
        ? fixedAddress.origin
        : `http://${hostHeader}`
      const path = new URL(req.url).pathname
      if (path === INFO_PATH) {
        return new Response(
          JSON.stringify({
            version: VERSION,
            name: hostName,
            engine,
            nativeEngine,
            port: boundPort,
            peers: hub.onlinePeerCount,
            online: hub.hostOnline,
          }),
          {
            headers: {
              'Content-Type': 'application/json',
              'Cache-Control': 'no-store',
            },
          }
        )
      }
      if (path === SOCKET_PATH) {
        const source = req.headers.get('origin')
        if (
          (source !== null &&
            source.toLowerCase() !== requestOrigin.toLowerCase()) ||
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
              `connect-src 'self' ${requestOrigin.replace(/^http/, 'ws')}`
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
  const boundPort = server.port ?? port
  const beacon =
    port !== 0 && !host.startsWith('127.')
      ? startBeacon(host, {
          name: hostName,
          engine,
          nativeEngine,
          port: boundPort,
          isOnline: () => hub.hostOnline,
          onlinePeers: () => hub.onlinePeerCount,
        })
      : undefined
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
  const displayOrigin =
    origin ??
    (wildcard ? `http://${suggestedAddress()}:${boundPort}` : server.url.origin)
  return {
    url: `${displayOrigin}/#host=${hub.hostToken}`,
    joinUrl: `${displayOrigin}${JOIN_PATH}`,
    async stop() {
      beacon?.stop()
      clearInterval(pendingTimer)
      clearInterval(timer)
      await server.stop(true)
    },
  }
}

import { expect, it } from 'bun:test'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { existsSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fetch, spawnSync } from 'bun'
import { privateAddress } from '../../../scripts/cluster/address'
import { startServer } from '../../../scripts/cluster/server'
import {
  claimHost,
  type HostEvent,
  INFO_PATH,
  JOIN_PATH,
  SOCKET_PATH,
  VERSION,
} from '../../../src/features/environments/protocol'

const loopback = { host: '127.0.0.1', port: 0 }

it('only accepts explicit loopback, LAN and tailnet IPv4 addresses', () => {
  const allowed = [
    '127.0.0.1',
    '10.8.0.1',
    '192.168.1.1',
    '172.16.0.1',
    '172.31.255.254',
    '100.64.0.1',
    '100.127.255.254',
  ]
  const denied = [
    '0.0.0.0',
    '::',
    'localhost',
    '8.8.8.8',
    '10.0.0.256',
    '127.1',
    '192.169.0.1',
    '172.15.255.255',
    '172.32.0.0',
    '100.63.255.255',
    '100.128.0.0',
  ]
  expect([...allowed, ...denied].filter(privateAddress)).toEqual(allowed)
})

it('rejects invalid ports and requires a bare HTTPS proxy origin', async () => {
  for (const port of [-1, 1.5, 65536]) {
    await expect(startServer({ ...loopback, port })).rejects.toThrow(/port/)
  }
  for (const origin of ['', 'http://host.test', 'https://host.test/path']) {
    await expect(startServer({ ...loopback, origin })).rejects.toThrow(/origin/)
  }
  const hostCli = join(import.meta.dir, '../../../scripts/cluster/host.ts')
  for (const badPort of ['', '46003abc', '1e3']) {
    const result = spawnSync(
      [process.execPath, '--no-install', hostCli, '--port', badPort],
      { stdin: 'ignore', timeout: 2_000 }
    )
    expect(result.exitCode).toBe(1)
    expect(result.stderr.toString()).toContain('--port')
  }
})

const built = existsSync(join(import.meta.dir, '../../../dist/index.html'))
it.if(built)(
  'serves the join UI without disclosing the controller token and restricts socket origins',
  async () => {
    const server = await startServer(loopback)
    const previous = globalThis.Response
    try {
      // Bun.serve requires native responses, while the UI test preload installs Happy DOM's.
      const native = process.getBuiltinModule('undici') as Pick<
        typeof globalThis,
        'Response'
      >
      globalThis.Response = native.Response
      const { origin, host, hash } = new URL(server.url)
      const token = new URLSearchParams(hash.slice(1)).get('host')
      if (!token) throw new Error('Missing host link')
      const response = await fetch(origin + JOIN_PATH)
      expect(response.status).toBe(200)
      expect(response.headers.get('cache-control')).toBe('no-store')
      expect(response.headers.get('referrer-policy')).toBe('no-referrer')
      const csp = response.headers.get('content-security-policy') ?? ''
      expect(csp).toContain(`connect-src 'self' ws://${host}`)
      expect(csp).not.toContain('cloudflareinsights')
      expect(csp).not.toContain('\r')
      const html = await response.text()
      expect(html).toMatch(/<meta name="seed-cluster" content="[0-9a-f]{64}">/)
      expect(html).not.toContain(token)
      const assetPath = html.match(/src="(\/assets\/[^"]+)"/)?.[1]
      if (!assetPath) throw new Error('Missing built asset reference')
      const asset = await fetch(origin + assetPath)
      expect(asset.status).toBe(200)
      expect(asset.headers.get('x-content-type-options')).toBe('nosniff')
      expect((await fetch(`${origin}/_headers`)).status).toBe(404)
      expect((await fetch(origin, { method: 'POST' })).status).toBe(403)
      expect(
        (await fetch(origin, { headers: { host: 'other.test' } })).status
      ).toBe(403)

      const socket = (source: string) =>
        fetch(origin + SOCKET_PATH, { headers: { origin: source } })
      expect((await socket('https://other.test')).status).toBe(403)
      expect((await socket(origin)).status).toBe(426)

      const info = await fetch(origin + INFO_PATH)
      expect(info.status).toBe(200)
      const metadata = (await info.json()) as {
        version: number
        engine: string
        nativeEngine: string
        peers: number
        online: boolean
      }
      expect(metadata.version).toBe(VERSION)
      expect(metadata.engine).toMatch(/^[0-9a-f]{64}$/)
      expect(metadata.nativeEngine).toMatch(/^native\//)
      expect(metadata.peers).toBe(0)
      expect(metadata.online).toBe(false)
    } finally {
      globalThis.Response = previous
      await server.stop()
    }
  }
)

it.if(built)(
  'normalizes Host case and default ports and isolates pending WS slots from authenticated peers',
  async () => {
    const probe = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: () => new Response(),
    })
    const proxyPort = probe.port
    await probe.stop(true)
    if (!proxyPort) throw new Error('Expected ephemeral port')
    const https = await startServer({
      host: '127.0.0.1',
      port: proxyPort,
      origin: 'https://host.example',
    })
    const server = await startServer(loopback)
    const previous = globalThis.Response
    const sockets: WebSocket[] = []
    try {
      const native = process.getBuiltinModule('undici') as Pick<
        typeof globalThis,
        'Response' | 'WebSocket'
      >
      globalThis.Response = native.Response
      const NativeWS = native.WebSocket
      // HTTPS proxy origin accepts uppercase Host and explicit :443, rejects :80.
      const proxyUrl = `http://127.0.0.1:${proxyPort}${JOIN_PATH}`
      expect(
        (await fetch(proxyUrl, { headers: { host: 'HOST.EXAMPLE' } })).status
      ).toBe(200)
      expect(
        (await fetch(proxyUrl, { headers: { host: 'host.example:443' } }))
          .status
      ).toBe(200)
      expect(
        (await fetch(proxyUrl, { headers: { host: 'host.example:80' } })).status
      ).toBe(403)

      const { origin, host, hash } = new URL(server.url)
      const token = new URLSearchParams(hash.slice(1)).get('host') ?? ''
      const engine = createHash('sha256')
        .update(
          await readFile(
            join(import.meta.dir, '../../../src/engine/pkg/seedfinder_bg.wasm')
          )
        )
        .digest('hex')

      const openWs = async () => {
        const ws = new NativeWS(`ws://${host}${SOCKET_PATH}`)
        sockets.push(ws)
        const inbox: string[] = []
        const waiters: ((text: string) => void)[] = []
        ws.addEventListener('message', (event) => {
          const text = String((event as MessageEvent).data)
          if (text === 'ping') return ws.send('pong')
          const resolve = waiters.shift()
          if (resolve) resolve(text)
          else inbox.push(text)
        })
        await once(ws, 'open')
        const next = () =>
          inbox.length
            ? Promise.resolve(JSON.parse(inbox.shift() ?? '') as HostEvent)
            : new Promise<HostEvent>((resolve) =>
                waiters.push((text) => resolve(JSON.parse(text) as HostEvent))
              )
        return { ws, next }
      }

      // Authenticate controller + 16 helpers (17 authenticated sockets).
      const ctrl = await openWs()
      ctrl.ws.send(
        JSON.stringify({
          type: 'hello',
          version: VERSION,
          engine,
          ...claimHost(token),
        })
      )
      expect((await ctrl.next()).type).toBe('roster')
      for (let i = 0; i < 16; i++) {
        const helper = await openWs()
        helper.ws.send(
          JSON.stringify({
            type: 'hello',
            version: VERSION,
            engine,
            role: 'join',
            device: { name: `H${i}`, capacity: 1, kind: 'headless' },
          })
        )
        await helper.next()
        await ctrl.next() // roster
      }

      // Failed hello closes promptly and does not hold a pending slot.
      const bad = await openWs()
      const badClosed = once(bad.ws, 'close')
      bad.ws.send(
        JSON.stringify({
          type: 'hello',
          version: VERSION,
          engine,
          role: 'resume',
          token: 'x'.repeat(32),
        })
      )
      const [closed] = await badClosed
      expect((closed as CloseEvent).code).toBe(4003)

      // 16 silent pending sockets fill only the pending pool; 17th is rejected,
      // while the 17 authenticated sockets never counted against pending.
      for (let i = 0; i < 16; i++) await openWs()
      expect(
        (await fetch(origin + SOCKET_PATH, { headers: { origin } })).status
      ).toBe(403)
    } finally {
      for (const ws of sockets) ws.close()
      globalThis.Response = previous
      await https.stop()
      await server.stop()
    }
  }
)

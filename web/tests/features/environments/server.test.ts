import { expect, it } from 'bun:test'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { fetch } from 'bun'
import { privateAddress } from '../../../scripts/cluster/address'
import { startServer } from '../../../scripts/cluster/server'
import {
  JOIN_PATH,
  SOCKET_PATH,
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
  for (const origin of ['http://host.test', 'https://host.test/path']) {
    await expect(startServer({ ...loopback, origin })).rejects.toThrow(/origin/)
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
      expect(response.headers.get('content-security-policy')).toContain(
        `connect-src 'self' ws://${host}`
      )
      const html = await response.text()
      expect(html).toMatch(/<meta name="seed-cluster" content="[0-9a-f]{64}">/)
      expect(html).not.toContain(token)
      expect((await fetch(`${origin}/_headers`)).status).toBe(404)
      expect((await fetch(origin, { method: 'POST' })).status).toBe(403)
      expect(
        (await fetch(origin, { headers: { host: 'other.test' } })).status
      ).toBe(403)

      const socket = (source: string) =>
        fetch(origin + SOCKET_PATH, { headers: { origin: source } })
      expect((await socket('https://other.test')).status).toBe(403)
      expect((await socket(origin)).status).toBe(426)
    } finally {
      globalThis.Response = previous
      await server.stop()
    }
  }
)

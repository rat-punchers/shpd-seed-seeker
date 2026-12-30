import { afterEach, describe, expect, it, jest } from 'bun:test'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { existsSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { Hub, type Socket } from '../../../scripts/cluster/hub'
import { startServer } from '../../../scripts/cluster/server'
import { Connection } from '../../../src/features/environments/connection'
import {
  claimHost,
  type HostEvent,
  SOCKET_PATH,
  VERSION,
} from '../../../src/features/environments/protocol'

class MemorySocket implements Socket {
  events: unknown[] = []
  closed?: number
  send(text: string) {
    this.events.push(JSON.parse(text))
    return text.length
  }
  close(code: number) {
    this.closed = code
  }
}

const built = existsSync(join(import.meta.dir, '../../../dist/index.html'))

describe('authenticated socket eviction and leave deadline', () => {
  afterEach(() => {
    jest.useRealTimers()
  })

  it('detaches authenticated helpers on invalid JSON (4001) and backpressure (4000)', () => {
    const hub = new Hub('engine')
    const host = new MemorySocket()
    hub.receive(
      host,
      JSON.stringify({
        type: 'hello',
        version: VERSION,
        engine: 'engine',
        ...claimHost(hub.hostToken),
      })
    )
    host.events.length = 0

    const pair = (name: string) => {
      hub.receive(host, JSON.stringify({ type: 'invite' }))
      const inv = host.events.shift() as { invite: { token: string } }
      const sock = new MemorySocket()
      hub.receive(
        sock,
        JSON.stringify({
          type: 'hello',
          version: VERSION,
          engine: 'engine',
          role: 'join',
          token: inv.invite.token,
          device: { name, capacity: 1, kind: 'headless' },
        })
      )
      const id = (sock.events[0] as { peer: { id: string } }).peer.id
      host.events.length = 0
      return { sock, id }
    }

    const bad = pair('BadJson')
    expect(hub.receive(bad.sock, '{broken')).toBe(false)
    expect(bad.sock.closed).toBe(4001)
    expect(hub.authenticated(bad.sock)).toBe(false)
    expect(host.events).toEqual([
      {
        type: 'roster',
        peers: [expect.objectContaining({ id: bad.id, online: false })],
      },
    ])
    host.events.length = 0
    expect(
      hub.receive(bad.sock, JSON.stringify({ type: 'failed', job: -1 }))
    ).toBe(false)
    expect(host.events).toEqual([])

    const slow = pair('SlowPeer')
    slow.sock.send = () => 0
    hub.receive(
      host,
      JSON.stringify({ type: 'send', id: slow.id, command: { type: 'stop' } })
    )
    expect(slow.sock.closed).toBe(4000)
    expect(hub.authenticated(slow.sock)).toBe(false)
    expect(host.events).toEqual([
      {
        type: 'roster',
        peers: expect.arrayContaining([
          expect.objectContaining({ id: slow.id, online: false }),
        ]),
      },
    ])
  })

  it.if(built)(
    'evicts authenticated helpers on binary and invalid JSON frames in startServer',
    async () => {
      const server = await startServer({ host: '127.0.0.1', port: 0 })
      const previous = globalThis.Response
      const sockets: WebSocket[] = []
      try {
        const native = process.getBuiltinModule('undici') as Pick<
          typeof globalThis,
          'Response' | 'WebSocket'
        >
        globalThis.Response = native.Response
        const NativeWS = native.WebSocket
        const { host, hash } = new URL(server.url)
        const token = new URLSearchParams(hash.slice(1)).get('host') ?? ''
        const engine = createHash('sha256')
          .update(
            await readFile(
              join(
                import.meta.dir,
                '../../../src/engine/pkg/seedfinder_bg.wasm'
              )
            )
          )
          .digest('hex')
        const connect = async () => {
          const ws = new NativeWS(`ws://${host}${SOCKET_PATH}`)
          sockets.push(ws)
          const inbox: HostEvent[] = []
          const waiters: ((e: HostEvent) => void)[] = []
          ws.addEventListener('message', (event) => {
            const text = String((event as MessageEvent).data)
            if (text === 'ping') return ws.send('pong')
            const parsed = JSON.parse(text) as HostEvent
            const resolve = waiters.shift()
            if (resolve) resolve(parsed)
            else inbox.push(parsed)
          })
          await once(ws, 'open')
          const next = () =>
            inbox.length
              ? Promise.resolve(inbox.shift() as HostEvent)
              : new Promise<HostEvent>((r) => waiters.push(r))
          return { ws, next }
        }
        const ctrl = await connect()
        ctrl.ws.send(
          JSON.stringify({
            type: 'hello',
            version: VERSION,
            engine,
            ...claimHost(token),
          })
        )
        expect((await ctrl.next()).type).toBe('roster')
        for (const [name, badFrame] of [
          ['BinaryHelper', new Uint8Array([1, 2, 3])],
          ['JsonHelper', '{not-json'],
        ] as const) {
          ctrl.ws.send(JSON.stringify({ type: 'invite' }))
          const inv = await ctrl.next()
          if (inv.type !== 'invitation' || !inv.invite)
            throw new Error('Expected invite')
          const helper = await connect()
          helper.ws.send(
            JSON.stringify({
              type: 'hello',
              version: VERSION,
              engine,
              role: 'join',
              token: inv.invite.token,
              device: { name, capacity: 1, kind: 'headless' },
            })
          )
          await helper.next()
          await ctrl.next() // invitation null
          await ctrl.next() // roster online
          const closed = once(helper.ws, 'close')
          helper.ws.send(badFrame)
          const roster = await ctrl.next()
          expect(roster.type).toBe('roster')
          if (roster.type === 'roster')
            expect(roster.peers.find((p) => p.name === name)?.online).toBe(
              false
            )
          const [ev] = await closed
          expect((ev as CloseEvent).code).toBe(4001)
        }
      } finally {
        for (const ws of sockets) ws.close()
        globalThis.Response = previous
        await server.stop()
      }
    }
  )

  it('does not let ping reset the 2s leave deadline in Connection', () => {
    jest.useFakeTimers()
    const savedWs = globalThis.WebSocket
    let closed = false
    let socket!: {
      readyState: number
      onmessage?: (e: { data: string }) => void
      send(text: string): void
      close(): void
    }
    class MockWS {
      static CONNECTING = 0
      static OPEN = 1
      readyState = 0
      onmessage?: (e: { data: string }) => void
      constructor() {
        socket = this
      }
      send() {}
      close() {
        closed = true
        this.readyState = 3
      }
    }
    Object.assign(globalThis, { WebSocket: MockWS })
    try {
      const conn = new Connection(
        { origin: 'http://127.0.0.1:46003', engine: 'e' },
        { role: 'resume', token: 'a'.repeat(32) },
        () => true,
        () => {}
      )
      conn.leave(2_000)
      jest.advanceTimersByTime(1_500)
      socket.onmessage?.({ data: 'ping' })
      expect(closed).toBe(false)
      jest.advanceTimersByTime(500)
      expect(closed).toBe(true)
    } finally {
      Object.assign(globalThis, { WebSocket: savedWs })
    }
  })
})

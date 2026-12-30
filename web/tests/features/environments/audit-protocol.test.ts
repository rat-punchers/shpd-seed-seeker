import { describe, expect, it, spyOn } from 'bun:test'
import { Hub, type Socket } from '../../../scripts/cluster/hub'
import { controller } from '../../../src/features/environments/controller'
import {
  openCluster,
  saveToken,
} from '../../../src/features/environments/entry'
import {
  claimHost,
  type Environment,
  MAX_FRAME_BYTES,
  MAX_PEERS,
  parseReport,
  VERSION,
  validName,
  validPeer,
} from '../../../src/features/environments/protocol'
import { TOTAL_SEEDS } from '../../../src/features/search/traversal'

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

describe('hub frame limits and auth return values', () => {
  it('rejects >512 KiB wrapped reports and malformed report shapes with 4001', () => {
    const hub = new Hub('engine')
    const send = (sock: Socket, msg: unknown) =>
      hub.receive(sock, JSON.stringify(msg))
    const host = new MemorySocket()
    expect(
      send(host, {
        type: 'hello',
        version: VERSION,
        engine: 'engine',
        ...claimHost(hub.hostToken),
      })
    ).toBe(true)
    expect(hub.authenticated(host)).toBe(true)
    host.events.length = 0

    const rogue = new MemorySocket()
    expect(
      send(rogue, {
        type: 'hello',
        version: VERSION,
        engine: 'engine',
        role: 'resume',
        token: 'z'.repeat(32),
      })
    ).toBe(false)
    expect(hub.authenticated(rogue)).toBe(false)
    expect(rogue.closed).toBe(4003)

    const pair = (name: string) => {
      send(host, { type: 'invite' })
      const inv = host.events.shift() as { invite: { token: string } }
      const sock = new MemorySocket()
      expect(
        send(sock, {
          type: 'hello',
          version: VERSION,
          engine: 'engine',
          role: 'join',
          token: inv.invite.token,
          device: { name, capacity: 1, kind: 'headless' },
        })
      ).toBe(true)
      host.events.length = 0
      return sock
    }

    const helper = pair('  Desk  ')
    // Raw report just under 512 KiB with valid match objects whose wrapped
    // HostEvent exceeds 512 KiB.
    const matches: { code: string; value: number; selectedTrinket: null }[] = []
    let raw = ''
    for (let i = 0; i < 15_000; i++) {
      matches.push({ code: 'AAA-AAA-AAA', value: i, selectedTrinket: null })
      const candidate = JSON.stringify({
        type: 'progress',
        job: -1,
        from: 0,
        to: 15_000,
        matches,
      })
      if (Buffer.byteLength(candidate, 'utf8') > MAX_FRAME_BYTES) break
      raw = candidate
    }
    expect(Buffer.byteLength(raw, 'utf8')).toBeLessThanOrEqual(MAX_FRAME_BYTES)
    expect(hub.receive(helper, raw)).toBe(false)
    expect(helper.closed).toBe(4001)
    expect(hub.authenticated(helper)).toBe(false)
    expect(host.events).toEqual([
      {
        type: 'roster',
        peers: [expect.objectContaining({ name: 'Desk', online: false })],
      },
    ])
    host.events.length = 0
    expect(
      send(helper, { type: 'progress', job: -1, from: 0, to: 1, matches: [] })
    ).toBe(false)
    expect(host.events).toEqual([])

    const bad = pair('Bad')
    expect(send(bad, { type: 'progress', job: -1, matches: 1 })).toBe(false)
    expect(bad.closed).toBe(4001)
    expect(hub.authenticated(bad)).toBe(false)
    expect(host.events).toEqual([
      {
        type: 'roster',
        peers: expect.arrayContaining([
          expect.objectContaining({ name: 'Bad', online: false }),
        ]),
      },
    ])
  })
})

describe('protocol validation parity', () => {
  it('trims device names before checking length and interior control chars', () => {
    expect(validName(`  ${'a'.repeat(40)}  `)).toBe(true)
    expect(validName('\nDesk\t')).toBe(true)
    expect(validName(`  ${'a'.repeat(41)}  `)).toBe(false)
    expect(validName('Desk\nTwo')).toBe(false)
    expect(validName('   ')).toBe(false)
  })

  it('rejects oversized rosters, duplicate or local peer ids, and premature events', () => {
    const original = {
      WebSocket: globalThis.WebSocket,
      state: controller.state,
    }
    let activeSocket: {
      onmessage?: (event: { data: string }) => void
    }
    class MockWS {
      static OPEN = 1
      readyState = 1
      onmessage?: (event: { data: string }) => void
      constructor() {
        activeSocket = this
      }
      send() {}
      close() {}
    }
    const mkPeer = (id: string): Environment => ({
      id,
      name: `P${id}`,
      kind: 'browser',
      capacity: 1,
      workers: 1,
      enabled: true,
      online: true,
    })
    const feed = (payload: unknown, online = false) => {
      controller.connect(
        { origin: 'http://127.0.0.1:46003', engine: 'e' },
        claimHost('a'.repeat(32))
      )
      if (online)
        activeSocket.onmessage?.({
          data: JSON.stringify({ type: 'roster', peers: [] }),
        })
      activeSocket.onmessage?.({ data: JSON.stringify(payload) })
      return controller.state.status
    }
    Object.assign(globalThis, { WebSocket: MockWS })
    try {
      const cases: [unknown, boolean?][] = [
        [{ type: 'invitation', invite: null }],
        [{ type: 'report', id: 'a', report: { type: 'failed', job: -1 } }],
        [
          {
            type: 'roster',
            peers: Array.from({ length: MAX_PEERS + 1 }, (_, i) =>
              mkPeer(`p${i}`)
            ),
          },
        ],
        [{ type: 'roster', peers: [mkPeer('dup'), mkPeer('dup')] }],
        [{ type: 'roster', peers: [mkPeer('local')] }],
        [
          {
            type: 'invitation',
            invite: { token: 'b'.repeat(32), expiresAt: -1 },
          },
          true,
        ],
        [{ type: 'report', id: 42, report: { type: 'failed', job: -1 } }, true],
      ]
      for (const [payload, online] of cases)
        expect(feed(payload, online)).toBe('closed')
    } finally {
      controller.set(original.state)
      Object.assign(globalThis, { WebSocket: original.WebSocket })
    }
  })

  it('enforces Rust parity in parseReport and validPeer and strips unknown fields', () => {
    const peer: Environment = {
      id: 'a'.repeat(128),
      name: 'Peer',
      kind: 'native',
      capacity: 2,
      workers: 1,
      enabled: true,
      online: true,
    }
    expect(validPeer(peer)).toBe(true)
    expect(validPeer({ ...peer, id: 'a'.repeat(129) })).toBe(false)
    expect(parseReport({ type: 'failed', job: 0 })).toBeUndefined()
    expect(parseReport({ type: 'failed', job: 1 })).toBeUndefined()
    expect(parseReport({ type: 'failed', job: -1 })).toEqual({
      type: 'failed',
      job: -1,
    })
    for (const [from, to] of [
      [-1, 5],
      [5, 5],
      [6, 5],
      [0, TOTAL_SEEDS + 1],
    ])
      expect(
        parseReport({ type: 'progress', job: -1, from, to, matches: [] })
      ).toBeUndefined()
    const ok = { code: 'AAA-AAA-AAF', value: 5, selectedTrinket: null }
    for (const bad of [
      null,
      { ...ok, code: '' },
      { ...ok, code: 'A'.repeat(33) },
      { ...ok, value: 4 },
      { ...ok, value: 10 },
      { ...ok, value: 5.5 },
      { code: ok.code, value: 5 },
      { ...ok, selectedTrinket: '' },
      { ...ok, selectedTrinket: 'x'.repeat(65) },
      { ...ok, selectedTrinket: 123 },
    ])
      expect(
        parseReport({
          type: 'progress',
          job: -1,
          from: 5,
          to: 10,
          matches: [bad],
        })
      ).toBeUndefined()
    const m2 = { code: 'AAA-AAA-AAG', value: 6, selectedTrinket: 'mimic_tooth' }
    expect(
      parseReport({
        type: 'progress',
        job: -2,
        from: 5,
        to: 10,
        extraTop: true,
        matches: [
          { ...ok, extra: 'drop' },
          { ...m2, x: 1 },
        ],
      })
    ).toEqual({ type: 'progress', job: -2, from: 5, to: 10, matches: [ok, m2] })
  })

  it('treats empty #join= fragment as invalid invite instead of resuming grant', () => {
    const replace = spyOn(history, 'replaceState').mockImplementation(() => {})
    const marker = document.createElement('meta')
    marker.name = 'seed-cluster'
    marker.content = 'engine'
    document.head.append(marker)
    saveToken('helper', JSON.stringify({ token: 'a'.repeat(32), capacity: 2 }))
    try {
      const enrollment = openCluster(
        new URL('http://127.0.0.1:46003/join#join=')
      )
      expect(enrollment?.invitation).toBeUndefined()
      expect(enrollment?.resume).toBeUndefined()
    } finally {
      saveToken('helper')
      marker.remove()
      replace.mockRestore()
    }
  })
})

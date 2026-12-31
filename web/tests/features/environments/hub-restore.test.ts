import { expect, it } from 'bun:test'
import { Hub, type HubSnapshot } from '../../../scripts/cluster/hub'
import {
  MAX_MEMBERS,
  MAX_MEMBERS_PER_IP,
} from '../../../scripts/cluster/hub-state'
import {
  claimHost,
  MAX_FRAME_BYTES,
  VERSION,
} from '../../../src/features/environments/protocol'
import { makeAdapter } from '../../../worker/room-helpers'
import { FakeCfSocket } from './worker-harness'

function start() {
  const hub = new Hub('engine')
  const hello = { type: 'hello', version: VERSION, engine: 'engine' }
  const host = new FakeCfSocket()
  const controller = makeAdapter(host)
  const send = (message: object) =>
    hub.receive(controller, JSON.stringify(message))
  send({ ...hello, ...claimHost(hub.hostToken) })
  const join = (name: string, hash?: string) => {
    const ws = new FakeCfSocket()
    const socket = makeAdapter(ws)
    const device = { name, capacity: 2, kind: 'browser' }
    hub.receive(
      socket,
      JSON.stringify({ ...hello, role: 'join', device }),
      false,
      hash
    )
    return { ws, socket, id: ws.events()[0]?.peer.id as string }
  }
  return { hub, host, send, join, hello }
}

it('counts disabled members toward network limits but omits them from listings', () => {
  const { hub, send, join, host, hello } = start()
  send({ type: 'community', enabled: true, listed: true })
  const first = join('  Cafe\u0301  ', 'network-a')
  const paired = first.ws.events()[0]
  expect(paired.peer.name).toBe('Café')
  hub.takeLobbySync()
  send({ type: 'configure', id: first.id, enabled: false, name: '  E\u0301  ' })
  expect(first.ws.events().at(-1).peer.name).toBe('É')
  expect(hub.lobbyListing()?.helpers).toBe(0)
  expect(hub.takeLobbySync()).toBe('throttled')
  for (let i = 1; i < MAX_MEMBERS_PER_IP; i++) join('Peer', 'network-a')
  expect(join('Extra', 'network-a').ws.closed?.code).toBe(4003)
  const other = join('Other', 'network-b')
  expect(hub.lobbyListing()?.helpers).toBe(MAX_MEMBERS_PER_IP)
  expect(host.sent.join('')).not.toContain('network-a')
  const resume = (token: string, hash: string) => {
    const ws = new FakeCfSocket()
    hub.receive(
      makeAdapter(ws),
      JSON.stringify({ ...hello, role: 'resume', token }),
      false,
      hash
    )
    return ws
  }
  expect(resume(other.ws.events()[0].token, 'network-a').closed?.code).toBe(
    4003
  )
  expect(other.ws.closed).toBeUndefined()
  expect(resume(paired.token, 'network-a').closed).toBeUndefined()
  expect(first.ws.closed?.code).toBe(4002)
  expect(resume(paired.token, 'network-b').closed).toBeUndefined()
  expect(join('New', 'network-a').ws.closed).toBeUndefined()
  const saved = hub.snapshot()
  expect(saved.members[0]?.clientHash).toBe('network-b')
  const member = saved.members[0]
  if (!member) throw new Error('Missing member')
  member.clientHash = 'bad/ip'
  expect(
    Hub.restore(saved)
      .snapshot()
      .members.some((m) => m.peer.id === first.id)
  ).toBe(false)
})

it('retains online peers and prunes the oldest offline membership at capacity', () => {
  const { hub, join } = start()
  const first = join('online')
  const second = join('older')
  const third = join('newer')
  for (let i = 3; i < MAX_MEMBERS; i++) join('other')
  expect(join('full').ws.closed?.code).toBe(4003)
  expect(hub.onlinePeerCount).toBe(MAX_MEMBERS)
  hub.leave(second.socket)
  hub.leave(third.socket)
  const next = join('next')
  const ids = hub.snapshot().members.map(({ peer }) => peer.id)
  expect(ids).toHaveLength(MAX_MEMBERS)
  expect(ids).toContain(first.id)
  expect(ids).not.toContain(second.id)
  expect(ids).toContain(third.id)
  expect(ids).toContain(next.id)
})

it('filters stored member and activity data and strips extra fields on wake', () => {
  const { hub, join, send } = start()
  const good = join('Valid')
  join('Bad ID')
  join('Bad name')
  join('Bad credential')
  send({ type: 'community', enabled: true, listed: true, title: 'Friends' })
  const saved = hub.snapshot()
  const [one, two, three, four] = saved.members
  if (!one || !two || !three || !four || !saved.community)
    throw new Error('Missing snapshot')
  Object.assign(one.peer, { online: true, privateField: 'private' })
  one.contributor = 'invalid'
  two.peer.id = 'id/'.repeat(30)
  three.peer.name = 'name\u202e'
  four.credential = 'invalid'
  saved.community.title = 'bad\t'
  saved.activity = {
    jobs: [null],
    credits: [null, ['!bad', 20], ['a'.repeat(16), -12]],
    contributors: [{}, [123, { tokens: 0, lastAt: 0 }]],
  } as unknown as HubSnapshot['activity']
  const restored = Hub.restore(saved)
  expect(restored.lobbyListing()).toBeNull()
  const host = new FakeCfSocket()
  expect(restored.attach({ kind: 'host' }, makeAdapter(host))).toBe(true)
  expect(restored.lobbyListing()).toBeNull()
  expect(
    restored.attach(
      { kind: 'member', id: two.peer.id },
      makeAdapter(new FakeCfSocket())
    )
  ).toBe(false)
  const clean = restored.snapshot()
  expect(clean.members).toHaveLength(1)
  expect(clean.members[0]?.peer).toMatchObject({ id: good.id, online: false })
  expect(clean.members[0]?.contributor).toBeUndefined()
  expect(clean.activity).toBeUndefined()
  expect(JSON.stringify(clean)).not.toContain('privateField')
  expect(() => Hub.restore({ ...saved, hostDigest: 'bad' })).toThrow(TypeError)
})

it('limits serialized UTF-8 bytes even when a frame fits in UTF-16 code units', () => {
  const { hub, join } = start()
  const { ws, socket } = join('helper')
  const before = ws.sent.length
  const text = 'é'.repeat(MAX_FRAME_BYTES / 2)
  expect(socket.send(text)).toBeGreaterThan(0)
  expect(socket.send(`${text}!`)).toBe(0)
  expect(ws.sent).toHaveLength(before + 1)
  expect(
    hub.receive(socket, JSON.stringify({ type: 'failed', job: -1, text }))
  ).toBe(false)
  expect(ws.closed?.code).toBe(4001)
})

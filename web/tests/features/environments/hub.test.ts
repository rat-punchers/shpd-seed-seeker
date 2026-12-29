import { expect, it, setSystemTime } from 'bun:test'
import { Hub, type Socket } from '../../../scripts/cluster/hub'
import {
  type Assignment,
  type Credentials,
  claimHost,
  type Device,
  type Hello,
  type HelperEvent,
  type HostEvent,
  MAX_WORKERS,
  type Report,
  VERSION,
} from '../../../src/features/environments/protocol'
import { TOTAL_SEEDS } from '../../../src/features/search/traversal'

type Event = HostEvent | HelperEvent

class Client implements Socket {
  events: Event[] = []
  closed?: number
  constructor(readonly hub: Hub) {}

  post(message: unknown) {
    this.hub.receive(this, JSON.stringify(message))
  }

  send(text: string) {
    this.events.push(JSON.parse(text))
    return text.length
  }

  close(code: number) {
    this.closed = code
  }

  next<T extends Event['type']>(type: T) {
    const event = this.events.shift()
    expect(event?.type).toBe(type)
    return event as Extract<Event, { type: T }>
  }
}

const device: Device = { name: 'Laptop', kind: 'browser', capacity: 2 }
const scan: Assignment = {
  type: 'scan',
  slot: 0,
  job: -7,
  queryJson: '{}',
  range: { startSeed: 10, endSeedExclusive: 20 },
}
const progress: Report = {
  type: 'progress',
  job: scan.job,
  from: 10,
  to: 20,
  matches: [],
}

function cluster() {
  const hub = new Hub('engine', 'native/build')
  function connect(
    credentials: Credentials,
    version = VERSION,
    engine = 'engine'
  ) {
    const client = new Client(hub)
    client.post({
      type: 'hello',
      version,
      engine,
      ...credentials,
    } satisfies Hello)
    return client
  }
  const controller = () => connect(claimHost(hub.hostToken))
  const host = controller()
  expect(host.next('roster').peers).toEqual([])

  function invite() {
    host.post({ type: 'invite' })
    const { invite } = host.next('invitation')
    if (!invite) throw new Error('Expected a pairing link')
    return invite
  }
  const join = (token: string, info = device) =>
    connect({ role: 'join', token, device: info })
  const resume = (token: string) => connect({ role: 'resume', token })

  function pair(info = device) {
    const link = invite()
    const helper = join(link.token, info)
    const { peer, token } = helper.next('paired')
    expect(token).not.toBe(link.token)
    expect(host.next('invitation').invite).toBeNull()
    expect(host.next('roster').peers).toContainEqual(peer)
    return { helper, peer, token, id: peer.id }
  }
  return { hub, host, controller, connect, invite, join, resume, pair }
}

it('only lets the controller assign work and attributes reports to their socket', () => {
  const { host, pair } = cluster()
  const first = pair()
  const { helper, id } = pair({ ...device, kind: 'headless' })
  expect(first.peer).toEqual({
    ...device,
    id: first.id,
    workers: 2,
    enabled: true,
    online: true,
  })
  const send = { type: 'send', id, command: scan }
  first.helper.post(send)
  first.helper.post({ type: 'invite' })
  first.helper.post({ type: 'forget', id })
  expect(first.helper.events).toEqual([])
  expect(helper.closed).toBeUndefined()
  expect(helper.events).toEqual([])
  expect(host.events).toEqual([])

  host.post(send)
  expect(helper.events).toEqual([scan])
  helper.post({ ...progress, id: first.id })
  expect(host.next('report')).toMatchObject({ id, report: progress })
  expect(first.helper.events).toEqual([])
})

it('rejects incompatible clients and keeps the link valid only for joining once', () => {
  const { hub, connect, invite, join, resume } = cluster()
  const { token } = invite()
  const hello = { role: 'join', token, device } as const
  expect(connect(hello, VERSION + 1).closed).toBe(4004)
  expect(connect(hello, VERSION, 'other-engine').closed).toBe(4004)
  expect(connect(claimHost(token)).closed).toBe(4003)
  expect(resume(token).closed).toBe(4003)
  expect(join(hub.hostToken).closed).toBe(4003)
  const paired = join(token).next('paired')
  expect(join(token).closed).toBe(4003)
  expect(connect(claimHost(paired.token)).closed).toBe(4003)
  const host = claimHost(hub.hostToken)
  expect(connect({ ...host, generation: hub.hostToken }).closed).toBe(4003)
  expect(
    connect({ role: 'host', token: hub.hostToken, resume: true }).closed
  ).toBe(4002)
  expect(connect(host, VERSION, 'native/other').closed).toBe(4004)
  const native = connect(host, VERSION, 'native/build')
  expect(native.next('roster').peers).toHaveLength(1)
})

it('rejects replaced, revoked and expired invitations', () => {
  const { host, invite, join } = cluster()
  const replaced = invite()
  const revoked = invite()
  expect(join(replaced.token).closed).toBe(4003)
  host.post({ type: 'revoke' })
  expect(host.next('invitation').invite).toBeNull()
  expect(join(revoked.token).closed).toBe(4003)
  try {
    setSystemTime(new Date('2026-01-01T00:00:00Z'))
    const link = invite()
    expect(link.expiresAt).toBe(Date.now() + 5 * 60_000)
    setSystemTime(link.expiresAt)
    expect(join(link.token).closed).toBe(4003)
  } finally {
    setSystemTime()
  }
})

it('limits advertised capacity and counts offline peers until forgotten', () => {
  const { host, hub, invite, join, pair } = cluster()
  const { token } = invite()
  for (const capacity of [0, 1.5, MAX_WORKERS + 1])
    expect(join(token, { ...device, capacity }).closed).toBe(4003)
  expect(join(token, { ...device, name: '   ' }).closed).toBe(4003)
  const first = pair({ ...device, capacity: MAX_WORKERS })
  hub.leave(first.helper)
  host.next('roster')
  for (let i = 1; i < 16; i++) pair()
  const last = invite()
  expect(join(last.token).closed).toBe(4003)
  host.post({ type: 'forget', id: first.id })
  expect(host.next('roster').peers).toHaveLength(15)
  pair()
})

it('enforces capacity, configured slots, seed bounds and disabled state', () => {
  const { host, pair } = cluster()
  const { helper, id, peer } = pair()
  const settings = {
    type: 'configure',
    id,
    workers: 1,
    enabled: true,
    name: 'Desk',
  }
  for (const workers of [0, 1.5, 3]) host.post({ ...settings, workers })
  expect(host.events).toEqual([])
  expect(helper.events).toEqual([])
  host.post(settings)
  const configured = { ...peer, workers: 1, name: 'Desk' }
  expect(helper.next('settings').peer).toEqual(configured)
  expect(host.next('roster').peers).toEqual([configured])

  const send = (command: unknown) => host.post({ type: 'send', id, command })
  send({ ...scan, slot: 1 })
  send({ ...scan, range: { startSeed: 1, endSeedExclusive: 1 } })
  send({ ...scan, range: { startSeed: 0, endSeedExclusive: TOTAL_SEEDS + 1 } })
  send(scan)
  expect(helper.next('scan')).toEqual(scan)
  host.post({ ...settings, enabled: false })
  expect(helper.next('settings').peer.enabled).toBe(false)
  expect(host.next('roster').peers).toEqual([{ ...configured, enabled: false }])
  send(scan)
  helper.post(progress)
  send({ type: 'stop' })
  expect(helper.events).toEqual([{ type: 'stop' }])
  expect(host.events).toEqual([])
})

it('resumes the same peer without replaying work or accepting late events from a replaced socket', () => {
  const { hub, host, pair, resume } = cluster()
  const { helper, id, peer, token } = pair()
  hub.leave(helper)
  expect(host.next('roster').peers).toEqual([{ ...peer, online: false }])
  host.post({ type: 'send', id, command: scan })
  const old = resume(token)
  expect(old.next('paired').peer).toEqual(peer)
  expect(old.events).toEqual([])
  expect(host.next('roster').peers).toEqual([peer])

  const current = resume(token)
  expect(old.closed).toBe(4002)
  expect(current.next('paired').peer).toEqual(peer)
  expect(host.next('roster').peers).toEqual([{ ...peer, online: false }])
  expect(host.next('roster').peers).toEqual([peer])
  hub.leave(old)
  old.post(progress)
  expect(host.events).toEqual([])
  host.post({ type: 'send', id, command: scan })
  expect(current.events).toEqual([scan])
  current.post(progress)
  expect(host.events).toEqual([{ type: 'report', id, report: progress }])
})

it('stops all helpers on host loss, invalidates links and ignores a late host close', () => {
  const { host, hub, pair, invite, join, controller } = cluster()
  const a = pair()
  const b = pair()
  const link = invite()
  const next = controller()
  expect(host.closed).toBe(4002)
  expect(next.next('roster').peers).toEqual([a.peer, b.peer])
  expect(join(link.token).closed).toBe(4003)
  host.post({ type: 'forget', id: a.id })
  hub.leave(host)
  for (const { helper, id } of [a, b]) {
    next.post({ type: 'send', id, command: scan })
    expect(helper.next('stop')).toEqual({ type: 'stop' })
    expect(helper.next('scan')).toEqual(scan)
  }
  hub.leave(next)
  for (const { helper } of [a, b])
    expect(helper.events).toEqual([{ type: 'stop' }])
})

it('closes a controller that missed a report and stops its helpers on disconnect', () => {
  const { hub, host, pair } = cluster()
  const { helper, id } = pair()
  host.post({ type: 'send', id, command: scan })
  expect(helper.next('scan')).toEqual(scan)
  host.send = () => 0
  helper.post(progress)
  expect(host.closed).toBe(4000)
  hub.leave(host)
  expect(helper.events).toEqual([{ type: 'stop' }])
})

it.each(['forget', 'leave'])(
  '%s detaches the helper and revokes its reconnect token',
  (action) => {
    const { host, pair, resume } = cluster()
    const { helper, id, token } = pair()
    host.post({ type: 'send', id, command: scan })
    expect(helper.next('scan')).toEqual(scan)
    if (action === 'forget') host.post({ type: 'forget', id })
    else helper.post({ type: 'leave' })
    expect(helper.closed).toBe(4003)
    expect(host.next('roster').peers).toEqual([])
    expect(resume(token).closed).toBe(4003)
    helper.post(progress)
    host.post({ type: 'send', id, command: scan })
    expect(host.events).toEqual([])
    expect(helper.events).toEqual([])
  }
)

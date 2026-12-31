import { expect, it } from 'bun:test'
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
  queryJson: '{"requirements":[{"kind":"ring","item":"ring_wealth"}]}',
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

  const join = (info = device) => connect({ role: 'join', device: info })
  const resume = (token: string) => connect({ role: 'resume', token })

  function pair(info = device) {
    const helper = join(info)
    const { peer, token } = helper.next('paired')
    expect(host.next('roster').peers).toContainEqual(peer)
    return { helper, peer, token, id: peer.id }
  }
  return { hub, host, controller, connect, join, resume, pair }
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

it('rejects incompatible clients and requires an online host for open joins', () => {
  const { hub, host, connect, join, resume } = cluster()
  const hello = { role: 'join', device } as const
  expect(connect(hello, VERSION + 1).closed).toBe(4004)
  expect(connect(hello, VERSION, 'other-engine').closed).toBe(4004)
  expect(resume('x'.repeat(32)).closed).toBe(4003)
  expect(resume(hub.hostToken).closed).toBe(4003)
  const paired = join().next('paired')
  expect(connect(claimHost(paired.token)).closed).toBe(4003)
  const hostClaim = claimHost(hub.hostToken)
  expect(connect({ ...hostClaim, generation: hub.hostToken }).closed).toBe(4003)
  expect(
    connect({ role: 'host', token: hub.hostToken, resume: true }).closed
  ).toBe(4002)
  expect(connect(hostClaim, VERSION, 'native/other').closed).toBe(4004)
  const native = connect(hostClaim, VERSION, 'native/build')
  expect(native.next('roster').peers).toHaveLength(1)
  hub.leave(host)
  hub.leave(native)
  expect(join().closed).toBe(4003)
})

it('limits advertised capacity and allows joining beyond 16 helpers', () => {
  const { host, hub, join, pair } = cluster()
  for (const capacity of [0, 1.5, MAX_WORKERS + 1])
    expect(join({ ...device, capacity }).closed).toBe(4003)
  expect(join({ ...device, name: '   ' }).closed).toBe(4003)
  const first = pair({ ...device, capacity: MAX_WORKERS })
  hub.leave(first.helper)
  host.next('roster')
  for (let i = 1; i < 20; i++) pair()
  host.post({ type: 'forget', id: first.id })
  expect(host.next('roster').peers).toHaveLength(19)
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

it('stops all helpers on host loss and ignores a late host close', () => {
  const { host, hub, pair, controller } = cluster()
  const a = pair()
  const b = pair()
  const next = controller()
  expect(host.closed).toBe(4002)
  expect(next.next('roster').peers).toEqual([a.peer, b.peer])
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

it('reconstructs commands from strict keys and canonical catalog queries', () => {
  const { host, pair } = cluster()
  const { helper, id } = pair()
  const send = (command: unknown) => host.post({ type: 'send', id, command })
  for (const command of [
    null,
    { type: 'stop', queryJson: scan.queryJson },
    { type: 'stop', slot: 2 },
    { type: 'stop', slot: null },
    { ...scan, extra: true },
    { ...scan, range: { ...scan.range, hidden: 'data' } },
    { ...scan, job: 0 },
    { ...scan, job: 1 },
    { ...scan, job: Number.MIN_SAFE_INTEGER - 1 },
    { ...scan, range: { startSeed: 0, endSeedExclusive: 16_777_217 } },
    { ...scan, queryJson: '{}' },
    { ...scan, queryJson: '{"requirements":[{"item":"unknown"}]}' },
    { ...scan, queryJson: '{"requirements":[{"kind":"ring","kind":"ring"}]}' },
  ])
    send(command)
  expect(helper.events).toEqual([])
  const raw = ' { "requirements": [ { "item": "ring_wealth" } ] } '
  send({ ...scan, queryJson: raw })
  send({ ...scan, queryJson: raw, slot: 1 })
  send({ type: 'stop', slot: 1 })
  send({ type: 'stop' })
  expect(helper.events).toEqual([
    scan,
    { ...scan, slot: 1 },
    { type: 'stop', slot: 1 },
    { type: 'stop' },
  ])
})

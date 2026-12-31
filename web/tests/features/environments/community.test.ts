import { expect, it, spyOn } from 'bun:test'
import { Hub } from '../../../scripts/cluster/hub'
import { readSummary } from '../../../scripts/cluster/public-activity'
import {
  type CommunitySnapshot,
  DAY,
  HOUR,
  type SearchSummary,
  UPDATE_MS,
} from '../../../src/features/environments/community'
import { controller } from '../../../src/features/environments/controller'
import { helperProfile } from '../../../src/features/environments/profile'
import {
  claimHost,
  type HostRequest,
  LOBBY_PATH,
  VERSION,
} from '../../../src/features/environments/protocol'
import {
  PublicRun,
  publicTarget,
} from '../../../src/features/environments/public-run'
import { PublicBoard } from '../../../worker/board'
import { ClusterLobby, handleWorkerRequest } from '../../../worker/index'
import { makeAdapter, pushLobbyUpdate } from '../../../worker/room-helpers'
import {
  FakeCfSocket,
  FakeStorage,
  makeWorkerHarness,
  NATIVE_ENGINE,
  ORIGIN,
  WASM_HASH,
} from './worker-harness'

const summary: SearchSummary = {
  run: 'a'.repeat(36),
  target: 'Ring of Wealth +3',
  item: 'ring_wealth',
  depth: 4,
  challenges: [],
  tested: 144,
  rate: 43,
  matches: 1,
  seeds: [{ code: 'AAA-AAA-AAA' }],
  phase: 'searching',
}

it('restores the same anonymous identity, including when typed without separators, and rejects typos', async () => {
  const profile = await helperProfile()
  expect(
    await helperProfile(profile.code.toLowerCase().replaceAll('-', ' '))
  ).toEqual(profile)
  expect((await helperProfile()).id).not.toBe(profile.id)
  const typo =
    profile.code.slice(0, -1) + (profile.code.endsWith('0') ? '1' : '0')
  await expect(helperProfile(typo)).rejects.toThrow('private code')
  await expect(helperProfile('AAA-AAA-AAA')).rejects.toThrow('private code')
})

it('counts assigned prefixes across two devices in the lobby without publishing private data', async () => {
  const { env, lobbyState } = makeWorkerHarness()
  let now = Date.now()
  const clock = spyOn(Date, 'now').mockImplementation(() => now)
  try {
    const hub = new Hub(WASM_HASH, NATIVE_ENGINE)
    const room = 'z'.repeat(24)
    const profile = await helperProfile()
    const hostSocket = new FakeCfSocket()
    const host = makeAdapter(hostSocket)
    const send = (message: object) => hub.receive(host, JSON.stringify(message))
    const hello = { type: 'hello', engine: WASM_HASH, version: VERSION }
    send({ ...hello, ...claimHost(hub.hostToken) })
    send({
      type: 'community',
      enabled: true,
      listed: true,
      title: 'Early ring',
      searching: true,
    })
    const token = hub.lobbyListing()?.joinToken
    const sync = () => pushLobbyUpdate(env, room, hub, true)
    await sync()
    const before = lobbyState.storage.puts
    const queryJson = '{"requirements":[{"kind":"ring","item":"ring_wealth"}]}'
    const proofs = [profile.proof, profile.proof, undefined]
    for (const [i, proof] of proofs.entries()) {
      const ws = new FakeCfSocket()
      const client = makeAdapter(ws)
      const device = { kind: 'browser', name: 'Private laptop', capacity: 1 }
      hub.receive(
        client,
        JSON.stringify({ ...hello, role: 'join', token, device, proof })
      )
      const { peer } = ws.events()[0]
      const job = -i - 1
      const from = i * 72
      const to = from + 72
      const command = {
        type: 'scan',
        slot: 0,
        job,
        queryJson,
        range: { startSeed: from, endSeedExclusive: to },
      }
      send({ type: 'send', id: peer.id, command })
      now += 1_000
      const report = { type: 'progress', job, from, to, matches: [] }
      hub.receive(client, JSON.stringify({ ...report, job: -50 }))
      hub.receive(client, JSON.stringify(report))
      hub.receive(client, JSON.stringify(report))
    }
    expect(lobbyState.storage.puts).toBe(before)
    send({
      type: 'community',
      enabled: true,
      summary: { ...summary, queryJson },
    })
    await sync()
    await sync()
    const url = `${ORIGIN}${LOBBY_PATH}`
    const legacy = (await (
      await handleWorkerRequest(new Request(url), env)
    ).json()) as CommunitySnapshot
    expect(legacy.searches[0]?.summary).toBeUndefined()
    expect(legacy.leaders).toBeUndefined()
    const read = async () =>
      (await (
        await handleWorkerRequest(new Request(`${url}?view=community`), env)
      ).json()) as CommunitySnapshot
    const publicData = await read()
    const publicRun = publicData.searches[0]?.summary?.run ?? ''
    expect(publicRun).toHaveLength(36)
    expect(publicRun).not.toBe(summary.run)
    expect(publicData.searches[0]?.summary).toMatchObject({
      ...summary,
      run: publicRun,
    })
    expect(publicData.leaders).toEqual([{ id: profile.id, tested: 144 }])
    expect(publicData.history.at(-1)?.rate).toBe(43)
    expect(publicData.finds).toHaveLength(1)
    for (const secret of [
      profile.code,
      profile.proof,
      'queryJson',
      'Private laptop',
    ])
      expect(JSON.stringify(publicData)).not.toContain(secret)
    expect(JSON.stringify(hub.snapshot())).not.toContain(profile.proof)
    expect(hostSocket.sent.join('')).not.toContain(profile.proof)
    send({ type: 'community', enabled: true, listed: false })
    send({ type: 'community', enabled: true, searching: true, summary })
    expect(hub.lobbyListing()).toBeNull()
    await sync()
    const restored = new ClusterLobby(lobbyState)
    const after = (await (
      await restored.fetch(
        new Request('https://lobby.internal/lobby?view=community')
      )
    ).json()) as CommunitySnapshot
    expect(after.searches).toEqual([])
    expect(after.leaders).toEqual(publicData.leaders)
    expect(after.finds).toEqual(publicData.finds)
    expect(JSON.stringify(after)).not.toContain(token ?? '')
    expect(JSON.stringify(after)).not.toContain(room)
  } finally {
    clock.mockRestore()
  }
})

it('starts with a clean public run, limits summaries and flushes new matches at pause', () => {
  const original = controller.get()
  const messages: HostRequest[] = []
  const spy = spyOn(controller, 'send').mockImplementation((msg) =>
    messages.push(structuredClone(msg))
  )
  const record = (n: number) => ({
    type: 'progress' as const,
    job: -1,
    from: n,
    to: n + 1,
    matches: [
      {
        code: `AAA-AAA-AA${String.fromCharCode(65 + n)}`,
        value: n,
        selectedTrinket: null,
      },
    ],
  })
  const community = {
    invite: { token: 'a'.repeat(32) },
    listed: true,
    title: 'Test',
  }
  const host = { ...original, cloud: true, status: 'online' as const }
  const run = new PublicRun(
    JSON.stringify({
      requirements: [{ item: 'ring_wealth', upgrade: { exact: 3 } }],
      max_depth: 4,
    })
  )
  try {
    controller.set(host)
    run.publish('searching', 0)
    run.record(record(0))
    expect(messages).toHaveLength(0)
    controller.set({ ...host, community })
    run.publish('searching', 1)
    for (let n = 1; n <= 4; n++) run.record(record(n))
    run.publish('searching', UPDATE_MS)
    expect(messages).toHaveLength(1)
    run.publish('searching', UPDATE_MS + 1)
    expect(messages[1]).toMatchObject({
      summary: {
        tested: 4,
        matches: 4,
        depth: 4,
        target: 'Ring of Wealth +3',
        seeds: [
          { code: 'AAA-AAA-AAE' },
          { code: 'AAA-AAA-AAD' },
          { code: 'AAA-AAA-AAC' },
        ],
      },
    })
    run.record(record(5))
    run.publish('paused', UPDATE_MS + 2)
    expect(messages[2]).toMatchObject({
      searching: false,
      summary: { phase: 'paused', rate: 1000, tested: 5 },
    })
    controller.set(host)
    run.publish('searching', UPDATE_MS + 3)
    expect(messages).toHaveLength(3)
    expect(JSON.stringify(messages)).not.toContain('AAA-AAA-AAA')
  } finally {
    spy.mockRestore()
    controller.set(original)
  }
})

it('bounds public metadata and speed history while keeping finds and scores', () => {
  expect(
    readSummary({ ...summary, seeds: [{ code: 'invalid' }] })
  ).toBeUndefined()
  expect(readSummary({ ...summary, rate: -1 })).toBeUndefined()
  expect(
    readSummary({
      ...summary,
      matches: 4,
      seeds: Array(4).fill(summary.seeds[0]),
    })
  ).toBeUndefined()
  const board = new PublicBoard(new FakeStorage().sql)
  const now = DAY + HOUR
  const listing = {
    room: 'a'.repeat(24),
    joinToken: 'b'.repeat(32),
    summary,
    updatedAt: now,
    helpers: 0,
    searching: true,
    title: 'Hunt',
  }
  board.prune(now)
  board.credit([{ id: 'a'.repeat(16), tested: 23 }])
  board.remember(listing, now)
  board.sample([listing, listing], now)
  board.sample([listing], now + 1)
  board.sample([], now + 2)
  expect(board.snapshot(now).history).toEqual([{ at: now, rate: 86 }])
  board.prune(now + HOUR)
  expect(board.snapshot(now + HOUR).history).toEqual([])
  board.prune(2 * DAY)
  expect(board.snapshot(2 * DAY).leaders).toEqual([
    { id: 'a'.repeat(16), tested: 23 },
  ])
  expect(board.snapshot(2 * DAY).finds).toHaveLength(1)
  board.prune(now + DAY)
  expect(board.snapshot(now + DAY).finds).toHaveLength(1)
})

it('describes per-item floor caps and alternatives from Find', () => {
  const target = publicTarget({
    requirements: [
      { kind: 'ring', item: 'ring_wealth', upgrade: 3, max_depth: 2 },
      {
        any_of: [
          { item: 'greatsword', effect: 'Blazing', max_depth: 4 },
          { item: 'wand_regrowth', max_depth: 4 },
        ],
      },
    ],
  })
  expect(target.depth).toBe(4)
  expect(target.target).toBe(
    'Ring of Wealth +3 by floor 2 · Greatsword (Blazing) or Wand of Regrowth'
  )
})

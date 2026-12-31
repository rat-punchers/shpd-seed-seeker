import { expect, it, spyOn } from 'bun:test'
import { Hub } from '../../../scripts/cluster/hub'
import {
  type CommunitySnapshot,
  DAY,
} from '../../../src/features/environments/community'
import { claimHost, VERSION } from '../../../src/features/environments/protocol'
import { ClusterLobby } from '../../../worker/lobby'
import { makeAdapter, pushLobbyUpdate } from '../../../worker/room-helpers'
import {
  FakeCfSocket,
  makeWorkerHarness,
  NATIVE_ENGINE,
  WASM_HASH,
} from './worker-harness'

it('keeps published codes after idle alarms, restarts and a rolling preview', async () => {
  const { env, lobbyState, lobby } = makeWorkerHarness()
  let hub = new Hub(WASM_HASH, NATIVE_ENGINE)
  const room = 'r'.repeat(24)
  const host = makeAdapter(new FakeCfSocket())
  const send = (message: object) => hub.receive(host, JSON.stringify(message))
  const update = async (codes: string[], matches = codes.length) => {
    send({
      type: 'community',
      enabled: true,
      searching: true,
      summary: {
        run: 'a'.repeat(36),
        target: 'Any ring',
        challenges: [],
        phase: 'searching',
        matches,
        tested: 100,
        rate: 12,
        seeds: codes.map((code) => ({
          code,
          foundAt: Number.MAX_SAFE_INTEGER,
        })),
      },
    })
    await pushLobbyUpdate(env, room, hub, true)
  }
  const read = async () => {
    const lobby = new ClusterLobby(lobbyState)
    const res = await lobby.fetch(
      new Request('https://lobby.internal/lobby?view=community')
    )
    return (await res.json()) as CommunitySnapshot
  }
  const start = Date.now()
  const clock = spyOn(Date, 'now').mockReturnValue(start)
  try {
    send({
      type: 'hello',
      engine: WASM_HASH,
      version: VERSION,
      ...claimHost(hub.hostToken),
    })
    send({ type: 'community', enabled: true, listed: true, title: 'Test' })
    const old = 'AAA-AAA-AAH'
    const recent = 'ABC-DEF-GHI'
    await update([old])
    expect((await read()).finds[0]?.foundAt).toBe(start)
    hub = Hub.restore(hub.snapshot())
    hub.attach({ kind: 'host' }, host)
    clock.mockReturnValue(start + DAY)
    await update([recent, old])
    const next = await read()
    expect(next.finds.map((f) => f.foundAt)).toEqual([start + DAY, start])
    expect(next.searches[0]?.summary?.seeds.map((s) => s.code)).toEqual([
      recent,
      old,
    ])
    clock.mockReturnValue(start + 2 * DAY)
    await update(['AAA-AAA-AAJ', 'AAA-AAA-AAI', recent], 4)
    await update(['AAA-AAA-AAJ', 'AAA-AAA-AAI', recent], 4)
    clock.mockReturnValue(start + 90 * DAY)
    await lobby.alarm()
    expect(lobbyState.storage.alarmAt).toBeNull()
    const after = await read()
    expect(after.searches).toEqual([])
    expect(after.history).toEqual([])
    expect(
      after.finds.flatMap((f) => f.summary.seeds.map((s) => s.code))
    ).toEqual(['AAA-AAA-AAJ', 'AAA-AAA-AAI', recent, old])
    expect(after.finds.at(-1)?.foundAt).toBe(start)
  } finally {
    clock.mockRestore()
  }
})

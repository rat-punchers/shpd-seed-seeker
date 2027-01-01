import { afterEach, beforeEach, describe, expect, it, spyOn } from 'bun:test'
import * as nativeHost from '../../../src/engine/native-host'
import {
  $contributions,
  controller,
} from '../../../src/features/environments/controller'
import {
  disconnectCloud,
  openCluster,
  startCloudCluster,
} from '../../../src/features/environments/entry'
import {
  $nativeHelper,
  $nativeRole,
  applyNativeCommunitySnapshot,
  initNativeEnvironments,
  type NativeCommunitySnapshot,
  type NativeControllerView,
} from '../../../src/features/environments/native-environments'
import {
  $communityBoost,
  PoolBoostClient,
  startPoolBoostIfEnabled,
} from '../../../src/features/environments/pool-boost'
import { fetchPoolStatus } from '../../../src/features/environments/pool-events'
import { $poolVolunteer } from '../../../src/features/environments/pool-packet-runner'
import { poolVolunteer } from '../../../src/features/environments/pool-volunteer'
import {
  $volunteerSchedule,
  DEFAULT_VOLUNTEER_SCHEDULE,
} from '../../../src/features/environments/volunteer-schedule'

const initialVol = $poolVolunteer.state
const ROOM = 'a'.repeat(24)

const baseView: NativeControllerView = {
  state: 'connecting',
  hosting: false,
  origin: null,
  error: null,
  local: true,
  searching: false,
  waiting: false,
  tested: 0,
  matches: 0,
  rate: 0,
  localTested: 0,
  localMatches: 0,
  localRate: 0,
  peers: [],
}

let apiCalls: Array<{ action: string; body: unknown }> = []
let apiSpy: ReturnType<typeof spyOn> | undefined

beforeEach(() => {
  apiCalls = []
  nativeHost.setNativeHostForTest(true, '0'.repeat(32))
  nativeHost.$nativeHost.set({
    enabled: true,
    status: 'ready',
    info: {
      name: 'Workstation',
      workers: 12,
      arch: 'x86_64',
      os: 'linux',
      game: '3.3.5',
      gpuMode: 'auto',
      gpuBuilt: false,
      gpuLockedOff: false,
      gpu: {
        state: 'unavailable',
        reason: null,
        deviceName: null,
        backend: null,
      },
    },
  })
  $volunteerSchedule.set({ ...DEFAULT_VOLUNTEER_SCHEDULE })
  $poolVolunteer.set({ ...initialVol, workers: 4 })
  applyNativeCommunitySnapshot({ role: 'local' })
})

afterEach(() => {
  apiSpy?.mockRestore()
  apiSpy = undefined
  nativeHost.setNativeHostForTest(undefined)
  controller.disconnect()
  $contributions.set(undefined)
  $nativeHelper.set(undefined)
  $nativeRole.set('local')
  $communityBoost.set(false)
  $volunteerSchedule.set({ ...DEFAULT_VOLUNTEER_SCHEDULE })
  $poolVolunteer.set({ ...initialVol, workers: 2 })
})

describe('native API routing and polling', () => {
  it('routes controller, entry, pool status, boost, and guild actions to nativeApi', async () => {
    apiSpy = spyOn(nativeHost, 'nativeApi').mockImplementation((async (
      action: string,
      body?: string | object
    ) => {
      apiCalls.push({ action, body })
      if (action === 'pool-status')
        return {
          volunteers: 5,
          activeHelpers: 2,
          searches: 1,
          rate: 800,
          packetMs: 1000,
        }
      if (action === 'cloud-room')
        return {
          role: 'host',
          room: ROOM,
          title: 'Community seed hunt',
          enabled: false,
          listed: false,
          link: null,
          stats: baseView,
        } satisfies NativeCommunitySnapshot
      if (action === 'volunteer')
        return {
          role: 'guild',
          stats: {
            state: 'connecting',
            workers: 12,
            rate: 0,
            tested: 0,
            volunteers: 1,
            searches: 0,
            schedule: DEFAULT_VOLUNTEER_SCHEDULE,
            nextWindow: null,
            error: null,
          },
        } satisfies NativeCommunitySnapshot
      return { role: 'local' } satisfies NativeCommunitySnapshot
    }) as typeof nativeHost.nativeApi)

    const peer = {
      id: 'p1',
      name: 'Node',
      kind: 'native' as const,
      capacity: 8,
      workers: 4,
      enabled: true,
      online: true,
    }
    controller.configure(peer, { workers: 6, enabled: false })
    controller.send({ type: 'forget', id: 'p1' })
    controller.send({
      type: 'community',
      enabled: true,
      listed: true,
      title: 'My Hunt',
      rotate: true,
    })

    const url = new URL(
      'http://127.0.0.1:46004/#abcdef0123456789abcdef0123456789'
    )
    expect(openCluster(url)).toBeUndefined()
    expect(url.hash).toBe('#abcdef0123456789abcdef0123456789')

    await startCloudCluster()
    disconnectCloud()
    expect(await fetchPoolStatus('http://127.0.0.1:46004')).toMatchObject({
      volunteers: 5,
      searches: 1,
    })

    $communityBoost.set(true)
    expect(
      startPoolBoostIfEnabled(1, 1, '{}', 0, 1e-6, () => {})
    ).toBeUndefined()
    expect(new PoolBoostClient(1, 1, '{}', 0, 1e-6, () => {}).ended).toBe(true)

    poolVolunteer.setWorkers(24)
    expect($poolVolunteer.state.workers).toBe(12)
    poolVolunteer.start('ignored-profile')
    expect($poolVolunteer.state).toMatchObject({
      active: true,
      status: 'connecting',
    })
    await Promise.resolve()
    poolVolunteer.setSchedule({
      enabled: true,
      days: ['mon'],
      start: '20:00',
      end: '23:00',
    })
    poolVolunteer.stop()
    await Promise.resolve()

    expect(apiCalls.map((c) => c.action)).toEqual([
      'configure',
      'configure',
      'share',
      'cloud-room',
      'leave',
      'pool-status',
      'volunteer',
      'configure',
      'leave',
    ])
    expect(apiCalls[0]?.body).toEqual({
      type: 'configure',
      id: 'p1',
      workers: 6,
      enabled: false,
    })
    expect(apiCalls[1]?.body).toEqual({ type: 'forget', id: 'p1' })
    expect(apiCalls[2]?.body).toEqual({
      enabled: true,
      listed: true,
      title: 'My Hunt',
      rotate: true,
    })
  })

  it('records error state if native guild start fails', async () => {
    apiSpy = spyOn(nativeHost, 'nativeApi').mockRejectedValue(
      new Error('Stop the search first.')
    )
    poolVolunteer.start()
    await Bun.sleep(0)
    expect($poolVolunteer.state).toMatchObject({
      active: false,
      status: 'error',
      error: 'Stop the search first.',
    })
  })

  it('polls community at 3s when local, 1s when active, and pauses when hidden', async () => {
    const delays: number[] = []
    const setTo = spyOn(globalThis, 'setTimeout').mockImplementation(((
      _fn: () => void,
      ms?: number
    ) => {
      delays.push(ms ?? 0)
      return delays.length
    }) as unknown as typeof setTimeout)
    apiSpy = spyOn(nativeHost, 'nativeApi').mockResolvedValue({ role: 'local' })
    const stop = initNativeEnvironments()
    try {
      await Bun.sleep(0)
      expect(delays.at(-1)).toBe(3_000)
      applyNativeCommunitySnapshot({
        role: 'guild',
        stats: {
          state: 'standby',
          workers: 4,
          rate: 0,
          tested: 0,
          volunteers: 1,
          searches: 0,
          schedule: null,
          nextWindow: null,
          error: null,
        },
      })
      expect(delays.at(-1)).toBe(1_000)

      const callsBefore = apiSpy.mock.calls.length
      Object.defineProperty(document, 'hidden', {
        configurable: true,
        value: true,
      })
      document.dispatchEvent(new Event('visibilitychange'))
      Object.defineProperty(document, 'hidden', {
        configurable: true,
        value: false,
      })
      document.dispatchEvent(new Event('visibilitychange'))
      await Bun.sleep(0)
      expect(apiSpy.mock.calls.length).toBeGreaterThan(callsBefore)
    } finally {
      Object.defineProperty(document, 'hidden', {
        configurable: true,
        value: false,
      })
      stop()
      setTo.mockRestore()
    }
  })
})

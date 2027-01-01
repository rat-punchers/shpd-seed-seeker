import { afterEach, beforeEach, describe, expect, it } from 'bun:test'
import * as nativeHost from '../../../src/engine/native-host'
import { communityShareLink } from '../../../src/features/environments/CommunityShare'
import {
  $contributions,
  controller,
  LOCAL,
} from '../../../src/features/environments/controller'
import {
  $nativeHelper,
  $nativeRole,
  applyNativeCommunitySnapshot,
  type NativeControllerView,
  type NativeGuildSnapshot,
} from '../../../src/features/environments/native-environments'
import { parseNativeJoinLink } from '../../../src/features/environments/native-protocol'
import { $poolVolunteer } from '../../../src/features/environments/pool-packet-runner'
import { shareHostTarget } from '../../../src/features/environments/ShareHost'
import {
  $volunteerSchedule,
  DEFAULT_VOLUNTEER_SCHEDULE,
  WEEKDAYS,
} from '../../../src/features/environments/volunteer-schedule'
import {
  resetResultsTabs,
  updateTabSearch,
} from '../../../src/features/search/tabs'

const initialVol = $poolVolunteer.state
const ROOM = 'a'.repeat(24)
const TOKEN = 'b'.repeat(32)
const INVITE = `https://seedseeker.nerdcoder.xyz/join?room=${ROOM}#join=${TOKEN}`

const view = (
  over: Partial<NativeControllerView> = {}
): NativeControllerView => ({
  state: 'online',
  hosting: true,
  origin: 'http://192.168.1.5:46003',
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
  ...over,
})

beforeEach(() => {
  nativeHost.setNativeHostForTest(true, '0'.repeat(32))
  resetResultsTabs()
  $volunteerSchedule.set({ ...DEFAULT_VOLUNTEER_SCHEDULE })
  $poolVolunteer.set({ ...initialVol, workers: 4 })
  applyNativeCommunitySnapshot({ role: 'local' })
})

afterEach(() => {
  nativeHost.setNativeHostForTest(undefined)
  controller.disconnect()
  $contributions.set(undefined)
  $nativeHelper.set(undefined)
  $nativeRole.set('local')
  $volunteerSchedule.set({ ...DEFAULT_VOLUNTEER_SCHEDULE })
  $poolVolunteer.set({ ...initialVol, workers: 2 })
  resetResultsTabs()
})

describe('applyNativeCommunitySnapshot', () => {
  it('maps guild active, scheduled, error, and never exposes match counts', () => {
    const schedule = {
      enabled: true,
      days: [...WEEKDAYS],
      start: '22:00',
      end: '06:00',
    }
    const rawGuild = {
      state: 'working',
      workers: 6,
      rate: 4200,
      tested: 99_000,
      packets: 5,
      volunteers: 8,
      searches: 3,
      matches: 999,
      schedule,
      nextWindow: null,
      error: null,
    } as unknown as NativeGuildSnapshot
    applyNativeCommunitySnapshot({ role: 'guild', stats: rawGuild })
    expect($nativeRole.state).toBe('guild')
    expect($poolVolunteer.state).toMatchObject({
      active: true,
      status: 'working',
      workers: 6,
      rate: 4200,
      tested: 99_000,
      packets: 5,
      poolVolunteers: 8,
      poolSearches: 3,
      pausedBySearch: false,
      pausedBySchedule: false,
      matches: 0,
    })
    expect($volunteerSchedule.state).toEqual(schedule)

    applyNativeCommunitySnapshot({
      role: 'guild',
      stats: { ...rawGuild, state: 'scheduled', rate: 0, nextWindow: '22:00' },
    })
    expect($poolVolunteer.state).toMatchObject({
      active: true,
      status: 'scheduled',
      pausedBySchedule: true,
      nextWindow: '22:00',
      matches: 0,
    })

    const edited = {
      enabled: true,
      days: ['sat' as const],
      start: '09:00',
      end: '17:00',
    }
    $volunteerSchedule.set(edited)
    applyNativeCommunitySnapshot({
      role: 'guild',
      stats: { ...rawGuild, state: 'error', workers: 0, error: 'Pool offline' },
    })
    expect($poolVolunteer.state).toMatchObject({
      active: false,
      status: 'error',
      workers: 6,
      error: 'Pool offline',
      matches: 0,
    })
    expect($volunteerSchedule.state).toEqual(edited)
  })

  it('maps cluster, host, helper, and local roles including contributions', () => {
    updateTabSearch(1, (s) => ({ ...s, state: 'running', sessionId: 7 }))
    applyNativeCommunitySnapshot({
      role: 'cluster',
      stats: view({
        searching: true,
        localTested: 1200,
        localMatches: 2,
        localRate: 300,
        tested: 3200,
        matches: 5,
        rate: 800,
        peers: [
          {
            id: 'p1',
            name: 'Laptop',
            kind: 'native',
            enabled: true,
            online: true,
            capacity: 8,
            workers: 4,
            active: 2,
            tested: 2000,
            matches: 3,
            rate: 500,
            error: null,
          },
        ],
      }),
    })
    expect(controller.state).toMatchObject({
      status: 'online',
      cloud: false,
      nativeOrigin: 'http://192.168.1.5:46003',
      local: true,
    })
    expect($contributions.state).toEqual({
      sessionId: 7,
      waiting: false,
      byId: {
        [LOCAL]: { tested: 1200, matches: 2, rate: 300, active: true },
        p1: { tested: 2000, matches: 3, rate: 500, active: true },
      },
    })

    applyNativeCommunitySnapshot({
      role: 'host',
      room: ROOM,
      title: 'Ring Hunt',
      enabled: true,
      listed: true,
      link: INVITE,
      stats: view({ state: 'reconnecting', origin: null }),
    })
    expect(controller.state).toMatchObject({
      status: 'reconnecting',
      cloud: true,
      room: ROOM,
      nativeInviteLink: INVITE,
      community: {
        title: 'Ring Hunt',
        listed: true,
        invite: { token: 'native' },
      },
    })

    applyNativeCommunitySnapshot({
      role: 'helper',
      stats: {
        state: 'searching',
        name: 'Workstation',
        capacity: 12,
        workers: 8,
        active: 4,
        tested: 5000,
        matches: 1,
        rate: 900,
        error: null,
      },
    })
    expect(controller.state.status).toBe('standalone')
    expect($nativeHelper.state?.name).toBe('Workstation')
    expect($contributions.state).toBeUndefined()

    $poolVolunteer.setState((s) => ({ ...s, active: true, status: 'working' }))
    applyNativeCommunitySnapshot({ role: 'local' })
    expect($nativeRole.state).toBe('local')
    expect($nativeHelper.state).toBeUndefined()
    expect($poolVolunteer.state).toMatchObject({
      active: false,
      status: 'idle',
    })

    $poolVolunteer.setState((s) => ({ ...s, status: 'error', error: 'Busy' }))
    applyNativeCommunitySnapshot({ role: 'local' })
    expect($poolVolunteer.state).toMatchObject({
      active: false,
      status: 'error',
      error: 'Busy',
    })
  })
})

describe('native share and community URL derivation', () => {
  it('derives LAN/loopback host URLs and cloud invite links accurately', () => {
    expect(
      shareHostTarget(
        true,
        'http://192.168.1.5:46003',
        'http://127.0.0.1:46004'
      )
    ).toEqual({ link: 'http://192.168.1.5:46003', loopback: false })
    expect(
      shareHostTarget(
        true,
        'http://127.0.0.1:46003',
        'http://192.168.1.5:46004'
      )
    ).toEqual({ link: 'http://127.0.0.1:46003', loopback: true })
    expect(
      shareHostTarget(false, undefined, 'http://192.168.1.5:46003')
    ).toEqual({ link: 'http://192.168.1.5:46003/join', loopback: false })

    expect(
      communityShareLink(true, INVITE, 'http://127.0.0.1:46004', ROOM, 'native')
    ).toBe(INVITE)
    expect(
      communityShareLink(
        false,
        undefined,
        'https://seedseeker.nerdcoder.xyz',
        ROOM,
        TOKEN
      )
    ).toBe(INVITE)
    expect(parseNativeJoinLink(INVITE)).toEqual({
      room: ROOM,
      joinToken: TOKEN,
    })
  })
})

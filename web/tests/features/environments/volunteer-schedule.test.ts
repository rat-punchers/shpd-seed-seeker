import { afterEach, beforeEach, describe, expect, it, spyOn } from 'bun:test'
import { $poolVolunteer } from '../../../src/features/environments/pool-packet-runner'
import { PoolVolunteerManager } from '../../../src/features/environments/pool-volunteer'
import {
  $volunteerSchedule,
  DEFAULT_VOLUNTEER_SCHEDULE,
  formatScheduleSummary,
  isScheduleActive,
  msUntilNextScheduleCheck,
  nextScheduleOpenLabel,
  normalizeSchedule,
  SCHEDULE_DAYS,
  type VolunteerSchedule,
  validateSchedule,
  WEEKDAYS,
  WEEKENDS,
} from '../../../src/features/environments/volunteer-schedule'

// Local calendar dates: 2026-06-01 is a Monday.
const localDate = (dayOffsetFromMon: number, hour: number, minute: number) =>
  new Date(2026, 5, 1 + dayOffsetFromMon, hour, minute, 0, 0)

class Emitter {
  private map = new Map<string, Set<(ev: unknown) => void>>()
  addEventListener(type: string, fn: (ev: unknown) => void) {
    const set = this.map.get(type) ?? new Set()
    set.add(fn)
    this.map.set(type, set)
  }
  emit(type: string, ev: unknown = {}) {
    for (const fn of this.map.get(type) ?? []) fn(ev)
  }
}

class MockSocket extends Emitter {
  static readonly OPEN = 1
  static readonly CLOSED = 3
  static instances: MockSocket[] = []
  readyState = MockSocket.OPEN
  sent: string[] = []
  constructor(readonly url: string) {
    super()
    MockSocket.instances.push(this)
  }
  send(data: string) {
    this.sent.push(data)
  }
  close() {
    this.readyState = MockSocket.CLOSED
  }
}

const savedWebSocket = globalThis.WebSocket
const initialVol = $poolVolunteer.state
const setUrl = (url: string) =>
  (
    window as unknown as { happyDOM?: { setURL: (u: string) => void } }
  ).happyDOM?.setURL(url)

beforeEach(() => {
  setUrl('https://seedseeker.nerdcoder.xyz/community')
  MockSocket.instances = []
  Object.assign(globalThis, { WebSocket: MockSocket })
  $volunteerSchedule.set({ ...DEFAULT_VOLUNTEER_SCHEDULE })
  $poolVolunteer.set({ ...initialVol, workers: 2 })
})

afterEach(() => {
  Object.assign(globalThis, { WebSocket: savedWebSocket })
  $volunteerSchedule.set({ ...DEFAULT_VOLUNTEER_SCHEDULE })
  $poolVolunteer.set({ ...initialVol, workers: 2 })
})

describe('volunteer-schedule evaluation', () => {
  it('treats disabled schedules as always active', () => {
    expect(
      isScheduleActive(DEFAULT_VOLUNTEER_SCHEDULE, localDate(0, 12, 0))
    ).toBe(true)
    expect(
      nextScheduleOpenLabel(DEFAULT_VOLUNTEER_SCHEDULE, localDate(0, 12, 0))
    ).toBeUndefined()
    expect(formatScheduleSummary(DEFAULT_VOLUNTEER_SCHEDULE)).toBe('Always on')
  })

  it('evaluates daytime [start, end) windows and next open labels', () => {
    const sched: VolunteerSchedule = {
      enabled: true,
      days: [...WEEKDAYS],
      start: '09:00',
      end: '17:00',
    }
    expect(isScheduleActive(sched, localDate(0, 8, 59))).toBe(false)
    expect(nextScheduleOpenLabel(sched, localDate(0, 8, 59))).toBe('09:00')
    expect(isScheduleActive(sched, localDate(0, 9, 0))).toBe(true)
    expect(isScheduleActive(sched, localDate(0, 16, 59))).toBe(true)
    expect(isScheduleActive(sched, localDate(0, 17, 0))).toBe(false)
    expect(nextScheduleOpenLabel(sched, localDate(0, 17, 0))).toBe('Tue 09:00')
    expect(nextScheduleOpenLabel(sched, localDate(4, 17, 0))).toBe('Mon 09:00')
    expect(formatScheduleSummary(sched)).toBe('Mon–Fri · 09:00–17:00')
  })

  it('wraps overnight windows into the next morning only after selected days', () => {
    const sched: VolunteerSchedule = {
      enabled: true,
      days: [...WEEKDAYS],
      start: '22:00',
      end: '06:00',
    }
    // Monday morning has Sunday as previous day (not selected) -> paused.
    expect(isScheduleActive(sched, localDate(0, 2, 0))).toBe(false)
    expect(nextScheduleOpenLabel(sched, localDate(0, 2, 0))).toBe('22:00')
    // Monday evening opens at 22:00 and spills into Tuesday 05:59.
    expect(isScheduleActive(sched, localDate(0, 22, 0))).toBe(true)
    expect(isScheduleActive(sched, localDate(1, 5, 59))).toBe(true)
    expect(isScheduleActive(sched, localDate(1, 6, 0))).toBe(false)
    // Friday night spills into Saturday morning until 06:00.
    expect(isScheduleActive(sched, localDate(5, 3, 0))).toBe(true)
    expect(isScheduleActive(sched, localDate(5, 6, 0))).toBe(false)
    expect(nextScheduleOpenLabel(sched, localDate(5, 6, 0))).toBe('Mon 22:00')
  })

  it('treats equal start and end as all day on selected days', () => {
    const sched: VolunteerSchedule = {
      enabled: true,
      days: [...WEEKENDS],
      start: '00:00',
      end: '00:00',
    }
    expect(isScheduleActive(sched, localDate(4, 23, 59))).toBe(false)
    expect(nextScheduleOpenLabel(sched, localDate(4, 23, 59))).toBe('Sat 00:00')
    expect(isScheduleActive(sched, localDate(5, 0, 0))).toBe(true)
    expect(isScheduleActive(sched, localDate(6, 23, 59))).toBe(true)
    expect(formatScheduleSummary(sched)).toBe('Sat–Sun · all day')

    const nonMidnight: VolunteerSchedule = {
      enabled: true,
      days: ['sat'],
      start: '19:30',
      end: '19:30',
    }
    expect(nextScheduleOpenLabel(nonMidnight, localDate(4, 10, 0))).toBe(
      'Sat 00:00'
    )
  })

  it('normalizes, validates, and bounds schedule check intervals', () => {
    expect(
      normalizeSchedule({
        enabled: true,
        days: ['sun', 'mon', 'sun', 'bogus'],
        start: '22:00',
        end: '06:00',
      })
    ).toEqual({
      enabled: true,
      days: ['mon', 'sun'],
      start: '22:00',
      end: '06:00',
    })
    expect(
      normalizeSchedule({
        enabled: true,
        days: [],
        start: '22:00',
        end: '06:00',
      }).enabled
    ).toBe(false)
    expect(
      validateSchedule({
        enabled: true,
        days: [],
        start: '22:00',
        end: '06:00',
      })
    ).toBeTruthy()
    expect(
      validateSchedule({
        enabled: true,
        days: [...SCHEDULE_DAYS],
        start: '25:00',
        end: '06:00',
      })
    ).toBeTruthy()
    expect(msUntilNextScheduleCheck(new Date(2026, 5, 1, 10, 0, 5, 0))).toBe(
      30_000
    )
    expect(msUntilNextScheduleCheck(new Date(2026, 5, 1, 10, 0, 55, 0))).toBe(
      5_250
    )
  })
})

describe('PoolVolunteerManager schedule runtime', () => {
  it('waits offline outside the window, connects on open, disconnects on close, and resumes on live disable', () => {
    let currentTime = localDate(0, 14, 0) // Mon 14:00 (outside 22:00-06:00)
    const timeouts: Array<() => void> = []
    const setTo = spyOn(globalThis, 'setTimeout').mockImplementation(((
      fn: () => void
    ) => {
      timeouts.push(fn)
      return timeouts.length
    }) as unknown as typeof setTimeout)

    $volunteerSchedule.set({
      enabled: true,
      days: [...WEEKDAYS],
      start: '22:00',
      end: '06:00',
    })
    const manager = new PoolVolunteerManager(() => currentTime)
    try {
      manager.start()
      expect($poolVolunteer.state).toMatchObject({
        active: true,
        status: 'scheduled',
        pausedBySchedule: true,
        nextWindow: '22:00',
      })
      expect(MockSocket.instances).toHaveLength(0)

      // Advance into active window (Mon 22:00) and fire schedule timer.
      currentTime = localDate(0, 22, 0)
      timeouts.at(-1)?.()
      expect($poolVolunteer.state).toMatchObject({
        active: true,
        status: 'connecting',
        pausedBySchedule: false,
        nextWindow: undefined,
      })
      expect(MockSocket.instances).toHaveLength(1)
      const ws1 = MockSocket.instances[0]
      ws1?.emit('open')
      ws1?.emit('message', {
        data: JSON.stringify({
          type: 'welcome',
          id: 'v1',
          volunteers: 3,
          searches: 1,
          packetMs: 1000,
        }),
      })
      expect($poolVolunteer.state.status).toBe('working')

      // Advance past overnight close (Tue 06:00) and fire schedule timer.
      currentTime = localDate(1, 6, 0)
      timeouts.at(-1)?.()
      expect(ws1?.readyState).toBe(MockSocket.CLOSED)
      expect($poolVolunteer.state).toMatchObject({
        active: true,
        status: 'scheduled',
        pausedBySchedule: true,
        nextWindow: '22:00',
        rate: 0,
      })
      expect(MockSocket.instances).toHaveLength(1)

      // Disabling schedule live immediately reconnects.
      manager.setSchedule({
        enabled: false,
        days: [...WEEKDAYS],
        start: '22:00',
        end: '06:00',
      })
      expect($poolVolunteer.state).toMatchObject({
        active: true,
        status: 'connecting',
        pausedBySchedule: false,
        nextWindow: undefined,
      })
      expect(MockSocket.instances).toHaveLength(2)
    } finally {
      manager.dispose()
      setTo.mockRestore()
    }
  })
})

import { type Codec, persistentStore } from '../../shared/store/persistent'

export const SCHEDULE_DAYS = [
  'mon',
  'tue',
  'wed',
  'thu',
  'fri',
  'sat',
  'sun',
] as const

export type ScheduleDay = (typeof SCHEDULE_DAYS)[number]

export const SCHEDULE_DAY_LABELS: Record<ScheduleDay, string> = {
  mon: 'Mon',
  tue: 'Tue',
  wed: 'Wed',
  thu: 'Thu',
  fri: 'Fri',
  sat: 'Sat',
  sun: 'Sun',
}

export const WEEKDAYS: readonly ScheduleDay[] = [
  'mon',
  'tue',
  'wed',
  'thu',
  'fri',
]
export const WEEKENDS: readonly ScheduleDay[] = ['sat', 'sun']

export interface VolunteerSchedule {
  enabled: boolean
  days: ScheduleDay[]
  start: string
  end: string
}

export const DEFAULT_VOLUNTEER_SCHEDULE: VolunteerSchedule = {
  enabled: false,
  days: [...SCHEDULE_DAYS],
  start: '22:00',
  end: '06:00',
}

export const VOLUNTEER_SCHEDULE_KEY = 'seed-seeker:volunteer-schedule'

const MINUTES_PER_DAY = 24 * 60
const JS_DAY_TO_SCHEDULE: readonly ScheduleDay[] = [
  'sun',
  'mon',
  'tue',
  'wed',
  'thu',
  'fri',
  'sat',
]
const DAY_SET = new Set<string>(SCHEDULE_DAYS)

export function parseTimeMinutes(value: string): number | null {
  const match = /^(\d{2}):(\d{2})$/.exec(value.trim())
  if (!match) return null
  const hour = Number(match[1])
  const minute = Number(match[2])
  if (hour > 23 || minute > 59) return null
  return hour * 60 + minute
}

export function formatMinutes(minutes: number): string {
  const normalized =
    ((minutes % MINUTES_PER_DAY) + MINUTES_PER_DAY) % MINUTES_PER_DAY
  const h = Math.floor(normalized / 60)
  const m = normalized % 60
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}`
}

export function canonicalDays(days: readonly string[]): ScheduleDay[] {
  const present = new Set(days.filter((d): d is ScheduleDay => DAY_SET.has(d)))
  return SCHEDULE_DAYS.filter((d) => present.has(d))
}

export function normalizeSchedule(raw: unknown): VolunteerSchedule {
  if (!raw || typeof raw !== 'object') return { ...DEFAULT_VOLUNTEER_SCHEDULE }
  const obj = raw as Record<string, unknown>
  const startMin =
    typeof obj.start === 'string' ? parseTimeMinutes(obj.start) : null
  const endMin = typeof obj.end === 'string' ? parseTimeMinutes(obj.end) : null
  const days = Array.isArray(obj.days)
    ? canonicalDays(obj.days.filter((d): d is string => typeof d === 'string'))
    : [...SCHEDULE_DAYS]
  const enabled = obj.enabled === true && days.length > 0
  return {
    enabled,
    days,
    start:
      startMin === null
        ? DEFAULT_VOLUNTEER_SCHEDULE.start
        : formatMinutes(startMin),
    end:
      endMin === null ? DEFAULT_VOLUNTEER_SCHEDULE.end : formatMinutes(endMin),
  }
}

export function validateSchedule(schedule: VolunteerSchedule): string | null {
  if (parseTimeMinutes(schedule.start) === null)
    return 'Start time must be HH:MM (00:00–23:59).'
  if (parseTimeMinutes(schedule.end) === null)
    return 'End time must be HH:MM (00:00–23:59).'
  if (schedule.enabled && canonicalDays(schedule.days).length === 0)
    return 'Select at least one day for the volunteer schedule.'
  return null
}

export function dayKeyFromDate(date: Date): ScheduleDay {
  return JS_DAY_TO_SCHEDULE[date.getDay()] ?? 'mon'
}

function prevDay(day: ScheduleDay): ScheduleDay {
  const idx = SCHEDULE_DAYS.indexOf(day)
  return SCHEDULE_DAYS[(idx + 6) % 7] ?? 'sun'
}

function addDays(day: ScheduleDay, offset: number): ScheduleDay {
  const idx = SCHEDULE_DAYS.indexOf(day)
  return SCHEDULE_DAYS[(idx + offset) % 7] ?? 'mon'
}

export function isScheduleActive(
  schedule: VolunteerSchedule,
  now: Date = new Date()
): boolean {
  if (!schedule.enabled) return true
  const days = canonicalDays(schedule.days)
  if (days.length === 0) return false
  const start = parseTimeMinutes(schedule.start)
  const end = parseTimeMinutes(schedule.end)
  if (start === null || end === null) return false
  const day = dayKeyFromDate(now)
  const minute = now.getHours() * 60 + now.getMinutes()
  if (start === end) return days.includes(day)
  if (start < end) return days.includes(day) && minute >= start && minute < end
  return (
    (days.includes(day) && minute >= start) ||
    (days.includes(prevDay(day)) && minute < end)
  )
}

export function nextScheduleOpenLabel(
  schedule: VolunteerSchedule,
  now: Date = new Date()
): string | undefined {
  if (!schedule.enabled || isScheduleActive(schedule, now)) return undefined
  const days = canonicalDays(schedule.days)
  if (days.length === 0) return undefined
  const start = parseTimeMinutes(schedule.start)
  const end = parseTimeMinutes(schedule.end)
  if (start === null || end === null) return undefined
  const openMinute = start === end ? 0 : start
  const day = dayKeyFromDate(now)
  const minute = now.getHours() * 60 + now.getMinutes()
  const time = formatMinutes(openMinute)
  if (days.includes(day) && minute < openMinute) return time
  for (let offset = 1; offset <= 7; offset++) {
    const candidate = addDays(day, offset)
    if (days.includes(candidate))
      return `${SCHEDULE_DAY_LABELS[candidate]} ${time}`
  }
  return undefined
}

export function msUntilNextScheduleCheck(now: Date = new Date()): number {
  const msPastMinute = now.getSeconds() * 1000 + now.getMilliseconds()
  const toNextMinute = 60_000 - msPastMinute + 250
  return Math.max(500, Math.min(30_000, toNextMinute))
}

export function formatScheduleSummary(schedule: VolunteerSchedule): string {
  if (!schedule.enabled) return 'Always on'
  const days = canonicalDays(schedule.days)
  let dayLabel: string
  if (days.length === 7) dayLabel = 'Every day'
  else if (
    days.length === WEEKDAYS.length &&
    WEEKDAYS.every((d, i) => days[i] === d)
  )
    dayLabel = 'Mon–Fri'
  else if (
    days.length === WEEKENDS.length &&
    WEEKENDS.every((d, i) => days[i] === d)
  )
    dayLabel = 'Sat–Sun'
  else dayLabel = days.map((d) => SCHEDULE_DAY_LABELS[d]).join(', ')
  return schedule.start === schedule.end
    ? `${dayLabel} · all day`
    : `${dayLabel} · ${schedule.start}–${schedule.end}`
}

const scheduleCodec: Codec<VolunteerSchedule> = {
  encode: (value) => JSON.stringify(normalizeSchedule(value)),
  decode: (text) => {
    try {
      return normalizeSchedule(JSON.parse(text))
    } catch {
      return { ...DEFAULT_VOLUNTEER_SCHEDULE }
    }
  },
}

export const $volunteerSchedule = persistentStore<VolunteerSchedule>(
  VOLUNTEER_SCHEDULE_KEY,
  DEFAULT_VOLUNTEER_SCHEDULE,
  scheduleCodec
)

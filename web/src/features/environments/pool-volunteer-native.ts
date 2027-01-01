import { nativeHostWorkers } from '../../engine/native-host'
import { plainError } from './client-frames'
import {
  configureNativeGuild,
  startNativeGuild,
  stopNativeGuild,
} from './native-environments'
import { $poolVolunteer } from './pool-packet-runner'
import {
  $volunteerSchedule,
  normalizeSchedule,
  type VolunteerSchedule,
} from './volunteer-schedule'

const clampGuildWorkers = (count: number) =>
  Math.max(
    1,
    Math.min(
      Math.max(1, Math.min(32, nativeHostWorkers())),
      Math.floor(count) || 1
    )
  )

const failNativeGuild = (err: unknown, fallback: string) =>
  $poolVolunteer.setState((prev) => ({
    ...prev,
    active: false,
    pausedBySchedule: false,
    nextWindow: undefined,
    rate: 0,
    status: 'error',
    error: plainError(err instanceof Error ? err.message : undefined, fallback),
  }))

export function beginNativeGuildVolunteer(): void {
  if ($poolVolunteer.state.active) return
  const workers = clampGuildWorkers($poolVolunteer.state.workers)
  $poolVolunteer.setState((prev) => ({
    ...prev,
    active: true,
    pausedBySearch: false,
    pausedBySchedule: false,
    nextWindow: undefined,
    error: undefined,
    status: 'connecting',
    workers,
  }))
  void startNativeGuild(workers, $volunteerSchedule.state).catch((err) =>
    failNativeGuild(err, 'Could not start Seed Guild volunteering.')
  )
}

export function stopNativeGuildVolunteer(): void {
  void stopNativeGuild().catch((err) =>
    failNativeGuild(err, 'Could not stop Seed Guild volunteering.')
  )
}

export function setNativeGuildWorkers(count: number): void {
  const workers = clampGuildWorkers(count)
  $poolVolunteer.setState((prev) => ({ ...prev, workers }))
  if ($poolVolunteer.state.active)
    void configureNativeGuild({ workers }).catch(() => {})
}

export function setNativeGuildSchedule(schedule: VolunteerSchedule): void {
  const next = normalizeSchedule(schedule)
  $volunteerSchedule.set(next)
  if ($poolVolunteer.state.active)
    void configureNativeGuild({ schedule: next }).catch(() => {})
}

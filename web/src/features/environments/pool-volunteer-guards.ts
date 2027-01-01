import { resultsTabsStore, searchingTabId } from '../search/tabs'
import { MAX_BUFFERED_BYTES } from './protocol'
import {
  $volunteerSchedule,
  isScheduleActive,
  msUntilNextScheduleCheck,
  nextScheduleOpenLabel,
} from './volunteer-schedule'

const PAUSE_CHANNEL = 'seed-seeker-pool-pause'

export interface ScheduleSnapshot {
  enabled: boolean
  pausedBySchedule: boolean
  nextWindow?: string
}

/** Coordinates search-pause, schedule-window timers, visibility wakeups, and screen wake lock. */
export class PoolVolunteerGuards {
  private readonly cleanups: Array<() => void> = []
  private channel?: BroadcastChannel
  private remoteSearching = false
  private scheduleTimer?: ReturnType<typeof setTimeout>
  private wakeLock?: WakeLockSentinel
  private wakeOwner?: object

  constructor(
    private readonly now: () => Date,
    onSearchChange: () => void,
    onScheduleChange: () => void
  ) {
    const unsubSchedule = $volunteerSchedule.subscribe(onScheduleChange)
    this.cleanups.push(() => unsubSchedule.unsubscribe())
    if (typeof window === 'undefined') return
    const unsubTabs = resultsTabsStore.subscribe(onSearchChange)
    this.cleanups.push(() => unsubTabs.unsubscribe())
    if (typeof document !== 'undefined') {
      const onVisibility = () => onScheduleChange()
      document.addEventListener('visibilitychange', onVisibility)
      this.cleanups.push(() =>
        document.removeEventListener('visibilitychange', onVisibility)
      )
    }
    if (typeof BroadcastChannel === 'undefined') return
    this.channel = new BroadcastChannel(PAUSE_CHANNEL)
    this.channel.onmessage = ({ data }) => {
      if (typeof data?.searching !== 'boolean') return
      this.remoteSearching = data.searching
      onSearchChange()
    }
    this.cleanups.push(() => this.channel?.close())
  }

  isBusy(): boolean {
    return (
      searchingTabId(resultsTabsStore.state) !== undefined ||
      this.remoteSearching
    )
  }

  broadcastSearching(searching: boolean) {
    try {
      this.channel?.postMessage({ searching })
    } catch {}
  }

  scheduleSnapshot(): ScheduleSnapshot {
    const schedule = $volunteerSchedule.state
    const now = this.now()
    const pausedBySchedule = !isScheduleActive(schedule, now)
    return {
      enabled: schedule.enabled,
      pausedBySchedule,
      nextWindow: pausedBySchedule
        ? nextScheduleOpenLabel(schedule, now)
        : undefined,
    }
  }

  armScheduleTimer(enabled: boolean, active: boolean, onTick: () => void) {
    this.clearScheduleTimer()
    if (!enabled || !active) return
    this.scheduleTimer = setTimeout(
      onTick,
      msUntilNextScheduleCheck(this.now())
    )
  }

  clearScheduleTimer() {
    clearTimeout(this.scheduleTimer)
    this.scheduleTimer = undefined
  }

  acquireWakeLock(owner: object) {
    this.wakeOwner = owner
    if (this.wakeLock || !navigator.wakeLock) return
    void navigator.wakeLock.request('screen').then(
      (lock) => {
        if (this.wakeOwner === owner) this.wakeLock = lock
        else void lock.release().catch(() => {})
      },
      () => {}
    )
  }

  releaseWakeLock() {
    this.wakeOwner = undefined
    void this.wakeLock?.release().catch(() => {})
    this.wakeLock = undefined
  }

  send(
    ws: WebSocket | undefined,
    payload: unknown,
    onFail: (msg: string) => void
  ): boolean {
    if (ws?.readyState !== WebSocket.OPEN) return false
    if (ws.bufferedAmount > MAX_BUFFERED_BYTES) {
      onFail('Pool connection overloaded.')
      return false
    }
    try {
      ws.send(payload === 'ping' ? payload : JSON.stringify(payload))
      return true
    } catch {
      onFail('Pool connection lost.')
      return false
    }
  }

  dispose() {
    this.clearScheduleTimer()
    this.releaseWakeLock()
    for (const cleanup of this.cleanups.splice(0)) cleanup()
  }
}

export function applyVolunteerStatus(
  pausedBySearch: boolean,
  pausedBySchedule: boolean
): 'paused' | 'scheduled' | 'connecting' {
  if (pausedBySearch) return 'paused'
  return pausedBySchedule ? 'scheduled' : 'connecting'
}

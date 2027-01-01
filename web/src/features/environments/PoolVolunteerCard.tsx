import {
  CalendarBlankIcon,
  LightningIcon,
  StopIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@seed-seeker/design/ui/dialog'
import { useStore } from '@tanstack/react-store'
import { useEffect, useRef, useState } from 'react'
import { maxWorkers } from '../../app/store/query'
import outdoors from '../../art/splashes/outdoors.webp'
import { $nativeHost, isNativeHost } from '../../engine/native-host'
import { compactNumber, formatRate } from '../../shared/format'
import { plainError } from './client-frames'
import { GuildSignup } from './GuildSignup'
import type { PoolStatusSnapshot } from './pool-protocol'
import {
  $poolVolunteer,
  fetchPoolStatus,
  type PoolVolunteerState,
  poolVolunteer,
} from './pool-volunteer'
import { VolunteerScheduleEditor } from './VolunteerScheduleEditor'
import { $volunteerSchedule, formatScheduleSummary } from './volunteer-schedule'
import { WorkerSelect } from './WorkerSelect'

const VISIBILITY_COOLDOWN_MS = 10_000
const FALLBACK_POLL_MS = 60_000
const POLL_TIMEOUT_MS = 12_000
const MAX_POLL_BACKOFF_MS = 5 * 60_000

function GuildActivity({
  paused,
  pool,
}: {
  paused: boolean
  pool?: PoolStatusSnapshot
}) {
  const [polled, setPolled] = useState<PoolStatusSnapshot | null>(null)
  const lastFetch = useRef(0)
  const failures = useRef(0)
  const backoffUntil = useRef(0)

  useEffect(() => {
    if (paused || pool !== undefined) return
    let active = true
    let inFlight: AbortController | null = null
    const poll = async () => {
      if (document.hidden || inFlight || Date.now() < backoffUntil.current)
        return
      const controller = new AbortController()
      inFlight = controller
      lastFetch.current = Date.now()
      const timeout = setTimeout(() => controller.abort(), POLL_TIMEOUT_MS)
      try {
        const next = await fetchPoolStatus(location.origin, controller.signal)
        if (!active || controller.signal.aborted) return
        if (next) {
          failures.current = 0
          backoffUntil.current = 0
          setPolled(next)
        } else {
          failures.current = Math.min(6, failures.current + 1)
          backoffUntil.current =
            Date.now() +
            Math.min(
              MAX_POLL_BACKOFF_MS,
              FALLBACK_POLL_MS * 2 ** (failures.current - 1)
            )
        }
      } finally {
        clearTimeout(timeout)
        if (inFlight === controller) inFlight = null
      }
    }
    const onVisibility = () => {
      if (
        document.hidden ||
        Date.now() - lastFetch.current < VISIBILITY_COOLDOWN_MS
      )
        return
      void poll()
    }
    if (Date.now() - lastFetch.current >= VISIBILITY_COOLDOWN_MS) void poll()
    const timer = setInterval(poll, FALLBACK_POLL_MS)
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      active = false
      inFlight?.abort()
      inFlight = null
      clearInterval(timer)
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [paused, pool])

  const { volunteers, searches } = pool ?? polled ?? {}
  if (!volunteers && !searches) return <span>Guests welcome</span>
  return (
    <span className="grid gap-0.5 tabular-nums">
      {volunteers ? (
        <span className="flex items-center gap-1.5 text-[#b9f5bd]">
          <span className="size-1.5 shrink-0 rounded-full bg-[#91ef98]" />
          {volunteers} {volunteers === 1 ? 'volunteer' : 'volunteers'} online
        </span>
      ) : null}
      {searches ? (
        <span>
          {searches} {volunteers ? 'boosted' : 'waiting'}{' '}
          {searches === 1 ? 'search' : 'searches'}
        </span>
      ) : null}
    </span>
  )
}

function GuildStatus({ vol }: { vol: PoolVolunteerState }) {
  const schedule = useStore($volunteerSchedule)
  const status = {
    idle: '',
    connecting: 'Connecting…',
    working: 'Boosting searches',
    standby: 'Waiting for the next search',
    paused: 'Paused until your Find search ends',
    scheduled: vol.nextWindow
      ? `Paused until ${vol.nextWindow}`
      : 'Paused by schedule',
    error: plainError(vol.error),
  }
  return (
    <div className="grid min-w-0 gap-1">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <h3 className="flex items-center gap-1.5 font-pixel text-px-1">
          <LightningIcon
            weight="fill"
            className="size-5 text-primary"
            aria-hidden
          />
          Seed Guild
        </h3>
        <span role="status" className="wrap-anywhere text-sm font-medium">
          {status[vol.status]}
        </span>
      </div>
      <p className="text-sm text-muted-foreground tabular-nums">
        {vol.status === 'working' && vol.rate > 0 && (
          <>{formatRate(vol.rate)} · </>
        )}
        {/* No match count: it would include the pool's hidden test packets. */}
        {compactNumber(vol.tested)} tested
        {schedule.enabled && <> · {formatScheduleSummary(schedule)}</>}
      </p>
    </div>
  )
}

function ScheduleDialog() {
  const schedule = useStore($volunteerSchedule)
  return (
    <Dialog>
      <DialogTrigger asChild>
        <Button variant="outline">
          <CalendarBlankIcon weight="duotone" aria-hidden /> Schedule
        </Button>
      </DialogTrigger>
      <DialogContent className="max-h-[92dvh] grid-cols-[minmax(0,1fr)] overflow-y-auto overscroll-contain">
        <DialogHeader>
          <DialogTitle>Volunteer schedule</DialogTitle>
          <DialogDescription>
            Changes take effect immediately.{' '}
            {isNativeHost()
              ? 'Runs on the host machine. Closing this page keeps volunteering.'
              : 'Keep this tab open to help.'}
          </DialogDescription>
        </DialogHeader>
        <VolunteerScheduleEditor
          value={schedule}
          onChange={(next) => poolVolunteer.setSchedule(next)}
        />
      </DialogContent>
    </Dialog>
  )
}

export function PoolVolunteerCard({
  paused = false,
  pool,
}: {
  paused?: boolean
  pool?: PoolStatusSnapshot
} = {}) {
  const vol = useStore($poolVolunteer)
  useStore($nativeHost, (state) => state.info?.workers)
  const [signupOpen, setSignupOpen] = useState(false)
  const max = Math.max(1, Math.min(32, maxWorkers()))
  const action = useRef<HTMLButtonElement>(null)
  const focusAction = () => action.current?.focus({ preventScroll: true })

  return (
    <section aria-label="Seed Guild" className="guild">
      {vol.active ? (
        <div className="community-panel stone flex flex-wrap items-center justify-between gap-3 bg-card">
          <GuildStatus vol={vol} />
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <WorkerSelect
              label="Volunteer workers"
              max={max}
              value={Math.min(vol.workers, max)}
              onChange={(n) => poolVolunteer.setWorkers(n)}
            />
            <ScheduleDialog />
            <Button
              ref={action}
              variant="outline"
              onClick={() => {
                poolVolunteer.stop()
                requestAnimationFrame(focusAction)
              }}
            >
              <StopIcon weight="fill" aria-hidden /> Stop
            </Button>
          </div>
        </div>
      ) : (
        <div className="guild-invite">
          <img
            className="guild-scene"
            alt=""
            src={outdoors}
            width="800"
            height="450"
          />
          <div className="guild-copy">
            <h3 className="font-pixel">
              Join the <span>Seed Guild</span>
            </h3>
            <p>
              Help players find rare seeds with your spare CPU.{' '}
              <span className="min-[864px]:block">
                We’ll pause while you search.
              </span>
            </p>
            <div className="guild-actions">
              <Dialog onOpenChange={setSignupOpen}>
                <DialogTrigger asChild>
                  <Button ref={action} size="lg">
                    <LightningIcon weight="fill" aria-hidden /> Volunteer
                  </Button>
                </DialogTrigger>
                <GuildSignup
                  workers={vol.workers}
                  max={max}
                  onStarted={focusAction}
                />
              </Dialog>
              <GuildActivity paused={paused || signupOpen} pool={pool} />
            </div>
            {vol.status === 'error' ? (
              <p role="alert" className="mt-2 wrap-anywhere text-[#ffbd85]">
                {plainError(vol.error)}
              </p>
            ) : vol.tested > 0 ? (
              <p role="status" className="mt-2">
                Thanks! You tested {compactNumber(vol.tested)} seeds{' '}
                {isNativeHost() ? 'on this host.' : 'in this tab.'}
              </p>
            ) : null}
          </div>
        </div>
      )}
    </section>
  )
}

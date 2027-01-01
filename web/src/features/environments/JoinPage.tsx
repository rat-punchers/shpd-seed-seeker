import {
  ArrowLeftIcon,
  LinkBreakIcon,
  PlugsConnectedIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { useEffect, useRef, useState } from 'react'
import { WorkspaceHeading } from '../../shared/ui/WorkspaceHeading'
import { type Enrollment, saveToken } from './entry'
import { HelperStats } from './HelperStats'
import { Helper, type HelperStatus } from './helper'
import { ProfileDialog } from './ProfileDialog'
import { $profile } from './profile'
import { MAX_NAME, MAX_WORKERS, validName } from './protocol'
import { WorkerSelect } from './WorkerSelect'

export interface JoinPageProps extends Enrollment {
  embedded?: boolean
  onBack?: () => void
}

/** No CPU work starts until the operator explicitly joins from this tab. */
export function JoinPage({
  endpoint,
  invitation,
  resume,
  embedded = false,
  onBack,
}: JoinPageProps) {
  const max = Math.max(
    1,
    Math.min(MAX_WORKERS, navigator.hardwareConcurrency || 1)
  )
  const profile = useStore($profile)
  const [ranked, setRanked] = useState(true)
  const [name, setName] = useState('My device')
  const [workers, setWorkers] = useState(1)
  const [saved, setSaved] = useState(resume)
  const [status, setStatus] = useState<HelperStatus>()
  const [left, setLeft] = useState(false)
  const helper = useRef<Helper | undefined>(undefined)
  const helping = Boolean(status && !left && !status.error)
  const openLocal = !endpoint.room && !invitation
  useEffect(() => {
    const onPageHide = () => helper.current?.close(false)
    window.addEventListener('pagehide', onPageHide)
    return () => {
      window.removeEventListener('pagehide', onPageHide)
      helper.current?.close(embedded)
      if (embedded && !endpoint.privateHost && helper.current)
        saveToken('helper')
    }
  }, [embedded, endpoint.privateHost])
  useEffect(() => {
    if (!helping || !navigator.wakeLock) return
    let cancelled = false
    let requesting = false
    let lock: WakeLockSentinel | undefined
    async function acquire() {
      if (cancelled || requesting || document.visibilityState !== 'visible')
        return
      requesting = true
      try {
        const next = await navigator.wakeLock.request('screen')
        if (cancelled) {
          void next.release().catch(() => {})
          return
        }
        const previous = lock
        lock = next
        void previous?.release().catch(() => {})
        next.addEventListener('release', () => {
          if (lock === next) lock = undefined
        })
      } catch {
        // Plain HTTP origins or battery policies may decline screen wake locks.
      } finally {
        requesting = false
      }
    }
    const onVisibility = () => {
      if (document.visibilityState === 'visible' && !lock) void acquire()
    }
    void acquire()
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      cancelled = true
      document.removeEventListener('visibilitychange', onVisibility)
      void lock?.release().catch(() => {})
      lock = undefined
    }
  }, [helping])

  function join() {
    if (helper.current || (!openLocal && !(invitation || saved))) return
    const proof = endpoint.room && ranked ? profile?.proof : undefined
    const credentials = saved
      ? {
          role: 'resume' as const,
          proof,
          token: saved.token,
          capacity: saved.capacity,
        }
      : {
          role: 'join' as const,
          proof,
          ...(invitation ? { token: invitation } : {}),
          device: { name, capacity: workers, kind: 'browser' as const },
        }
    helper.current = new Helper(
      endpoint,
      credentials,
      () =>
        new Worker(new URL('../search/worker.ts', import.meta.url), {
          type: 'module',
        }),
      (next, token) => {
        if (!endpoint.privateHost && token && next.peer)
          saveToken(
            'helper',
            JSON.stringify({
              token,
              capacity: next.peer.capacity,
              ...(endpoint.room ? { room: endpoint.room } : {}),
            })
          )
        else if (!endpoint.privateHost && next.error) saveToken('helper')
        setStatus(next)
      }
    )
    setStatus({ tested: 0, matches: 0, rate: 0, active: 0 })
  }

  function leave() {
    helper.current?.close(true)
    helper.current = undefined
    if (!endpoint.privateHost) saveToken('helper')
    setSaved(undefined)
    setLeft(true)
  }

  function reset() {
    helper.current?.close(false)
    helper.current = undefined
    if (!endpoint.privateHost) saveToken('helper')
    setSaved(undefined)
    setStatus(undefined)
    setLeft(false)
  }

  const error =
    status?.error ??
    (!openLocal && !invitation && !saved
      ? 'This page needs a room link.'
      : undefined)
  const content = (
    <div
      className={
        embedded
          ? 'grid min-w-0 gap-4 text-sm'
          : 'grid min-w-0 gap-5 p-5 text-sm sm:p-8'
      }
    >
      <div className="flex min-w-0 items-center justify-between gap-2 text-muted-foreground">
        <div className="flex min-w-0 items-center gap-2">
          <PlugsConnectedIcon aria-hidden className="size-5 shrink-0" />
          <span className="truncate">{new URL(endpoint.origin).host}</span>
        </div>
      </div>
      {left || error ? (
        <div className="space-y-3">
          <div className="space-y-1">
            <h1 className="text-lg font-semibold">
              {left ? 'Disconnected' : 'Unable to join'}
            </h1>
            {error ? <p role="alert">{error}</p> : null}
            {!openLocal ? (
              <p className="text-muted-foreground">
                {onBack
                  ? 'Pick another public search or paste a fresh link to keep helping.'
                  : 'To join again, open a current room link from Community or the host.'}
              </p>
            ) : null}
          </div>
          {openLocal && !endpoint.privateHost ? (
            <Button size="lg" onClick={reset}>
              <PlugsConnectedIcon /> Join again
            </Button>
          ) : onBack ? (
            <Button type="button" variant="outline" onClick={onBack}>
              <ArrowLeftIcon aria-hidden />{' '}
              {endpoint.privateHost ? 'Change host' : 'Back to searches'}
            </Button>
          ) : null}
        </div>
      ) : (
        <>
          {status ? (
            <HelperStats status={status} />
          ) : (
            <>
              <div className="space-y-1">
                {!embedded && (
                  <h1 className="font-pixel text-px-1">
                    {saved ? 'Reconnect this device' : 'Join as a helper'}
                  </h1>
                )}
                <p>
                  The host sees your device name and receives your matches.{' '}
                  {saved ? `Your CPU limit is ${saved.capacity}.` : null}
                </p>
              </div>
              {endpoint.room && (
                <div className="stone flex flex-wrap items-center justify-between gap-x-2 border bg-card p-2 text-xs">
                  <span>
                    {profile ? (
                      <label className="flex items-center gap-2">
                        <input
                          type="checkbox"
                          checked={ranked}
                          onChange={(e) => setRanked(e.target.checked)}
                          className="size-4 accent-primary"
                        />{' '}
                        Count public work on the all-time leaderboard
                      </label>
                    ) : (
                      'Helping as a guest'
                    )}
                  </span>
                  <ProfileDialog compact />
                </div>
              )}
              {!saved ? (
                <>
                  <label
                    htmlFor="device-name"
                    className="grid gap-1.5 font-semibold"
                  >
                    Device name
                    <Input
                      id="device-name"
                      value={name}
                      className="h-11 text-base"
                      maxLength={MAX_NAME}
                      onChange={(event) => setName(event.target.value)}
                    />
                  </label>
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="font-semibold">CPU limit</span>
                    <WorkerSelect
                      label="CPU limit"
                      value={workers}
                      max={max}
                      onChange={setWorkers}
                    />
                  </div>
                </>
              ) : null}
            </>
          )}
          <p className="text-muted-foreground">
            Keep this tab open. Helping uses CPU and battery.{' '}
            {embedded ? 'Closing this dialog stops your workers.' : ''}
          </p>
          {status ? (
            <Button variant="outline" size="lg" onClick={leave}>
              <LinkBreakIcon /> Stop helping
            </Button>
          ) : (
            <Button
              size="lg"
              onClick={join}
              disabled={!saved && !validName(name)}
            >
              <PlugsConnectedIcon />{' '}
              {saved
                ? 'Reconnect'
                : embedded
                  ? 'Start helping'
                  : 'Join cluster'}
            </Button>
          )}
        </>
      )}
    </div>
  )
  if (embedded) return content
  return (
    <main className="dungeon grid min-h-svh place-items-center py-4">
      <div className="workbench sm:max-w-lg">
        <WorkspaceHeading title="Seed Seeker" description="Search together" />
        {content}
      </div>
    </main>
  )
}

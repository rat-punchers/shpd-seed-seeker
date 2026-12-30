import {
  BroadcastIcon,
  LinkBreakIcon,
  PlugsConnectedIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useEffect, useRef, useState } from 'react'
import { compactNumber, formatRate } from '../../shared/format'
import { WorkspaceHeading } from '../../shared/ui/WorkspaceHeading'
import { type Enrollment, saveToken } from './entry'
import { Helper, type HelperStatus } from './helper'
import { MAX_NAME, MAX_WORKERS, validName } from './protocol'
import { WorkerSelect } from './WorkerSelect'

function HelperStats({ status }: { status: HelperStatus }) {
  const { peer, active, tested, matches, rate } = status
  const description = !peer
    ? 'Connecting…'
    : !peer.enabled
      ? 'Disabled by controller'
      : active > 0
        ? 'Searching'
        : 'Ready for searches'
  return (
    <>
      <div className="flex items-center gap-3" role="status">
        <BroadcastIcon
          aria-hidden
          weight="duotone"
          className="size-8 text-primary"
        />
        <div className="min-w-0">
          <h2 className="truncate font-semibold">{peer?.name}</h2>
          <p className="text-muted-foreground">{description}</p>
        </div>
      </div>
      <dl className="stone grid grid-cols-2 gap-4 border bg-card p-4 tabular-nums">
        {[
          ['Rate', formatRate(rate)],
          ['Workers', `${active} / ${peer?.workers ?? '—'}`],
          ['Tested', compactNumber(tested)],
          ['Matches sent', matches.toLocaleString()],
        ].map(([label, value]) => (
          <div key={label}>
            <dt className="text-xs font-semibold text-muted-foreground">
              {label}
            </dt>
            <dd className="font-mono text-xl font-semibold">{value}</dd>
          </div>
        ))}
      </dl>
    </>
  )
}

/** No CPU work starts until the operator explicitly joins from this tab. */
export function JoinPage({ endpoint, resume }: Enrollment) {
  const max = Math.max(
    1,
    Math.min(MAX_WORKERS, navigator.hardwareConcurrency || 1)
  )
  const [name, setName] = useState('My device')
  const [workers, setWorkers] = useState(1)
  const [saved, setSaved] = useState(resume)
  const [status, setStatus] = useState<HelperStatus>()
  const [left, setLeft] = useState(false)
  const helper = useRef<Helper | undefined>(undefined)
  const helping = Boolean(status && !left && !status.error)
  useEffect(() => {
    const onPageHide = () => helper.current?.close(false)
    window.addEventListener('pagehide', onPageHide)
    return () => {
      window.removeEventListener('pagehide', onPageHide)
      helper.current?.close(false)
    }
  }, [])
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
    if (helper.current) return
    const credentials = saved
      ? {
          role: 'resume' as const,
          token: saved.token,
          capacity: saved.capacity,
        }
      : {
          role: 'join' as const,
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
        if (token)
          saveToken(
            'helper',
            JSON.stringify({ token, capacity: saved?.capacity ?? workers })
          )
        else if (next.error) saveToken('helper')
        setStatus(next)
      }
    )
    setStatus({ tested: 0, matches: 0, rate: 0, active: 0 })
  }

  function leave() {
    helper.current?.close(true)
    helper.current = undefined
    saveToken('helper')
    setSaved(undefined)
    setLeft(true)
  }

  function reset() {
    helper.current?.close(false)
    helper.current = undefined
    saveToken('helper')
    setSaved(undefined)
    setStatus(undefined)
    setLeft(false)
  }

  const error = status?.error
  return (
    <main className="dungeon grid min-h-svh place-items-center py-4">
      <div className="workbench sm:max-w-lg">
        <WorkspaceHeading title="Seed Seeker" description="Search together" />
        <div className="grid min-w-0 gap-5 p-5 text-sm sm:p-8">
          <div className="flex min-w-0 items-center gap-2 text-muted-foreground">
            <PlugsConnectedIcon aria-hidden className="size-5 shrink-0" />
            <span className="truncate">{new URL(endpoint.origin).host}</span>
          </div>
          {left || error ? (
            <div className="space-y-3">
              <h1 className="text-lg font-semibold">
                {left ? 'Disconnected' : 'Unable to join'}
              </h1>
              {error ? <p role="alert">{error}</p> : null}
              <Button size="lg" onClick={reset}>
                <PlugsConnectedIcon /> Join again
              </Button>
            </div>
          ) : (
            <>
              {status ? (
                <HelperStats status={status} />
              ) : (
                <>
                  <div className="space-y-1">
                    <h1 className="font-pixel text-px-1">
                      {saved ? 'Reconnect this device' : 'Join as a helper'}
                    </h1>
                    <p>
                      Allow this host to run seed searches on your device and
                      receive matches.{' '}
                      {saved ? `Your CPU limit is ${saved.capacity}.` : null}
                    </p>
                  </div>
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
                Keep this tab open and the screen awake. Searching can drain
                your battery.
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
                  <PlugsConnectedIcon /> {saved ? 'Reconnect' : 'Join cluster'}
                </Button>
              )}
            </>
          )}
        </div>
      </div>
    </main>
  )
}

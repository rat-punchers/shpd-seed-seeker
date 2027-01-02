import { PlugsConnectedIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { useId, useState } from 'react'
import { type HelpTarget, startBrowserHelper } from './browser-helper'
import { showDevices } from './guides'
import { $profile } from './profile'
import { MAX_NAME, MAX_WORKERS, validName } from './protocol'
import { WorkerSelect } from './WorkerSelect'

/** Nothing runs here until the person at this device agrees to a CPU limit. */
export function HelpForm({ target }: { target: HelpTarget }) {
  const field = useId()
  const max = Math.max(
    1,
    Math.min(MAX_WORKERS, navigator.hardwareConcurrency || 1)
  )
  const [name, setName] = useState('My device')
  const [workers, setWorkers] = useState(1)
  const profile = useStore($profile)
  const [ranked, setRanked] = useState(true)
  const { origin, room } = target.endpoint
  return (
    <div className="stone grid min-w-0 gap-3 border bg-card p-3">
      <p className="wrap-anywhere">
        Lend this browser’s CPU to{' '}
        {room ? 'this search' : <strong>{new URL(origin).host}</strong>}. The
        host sees your device name and receives your matches.
      </p>
      <div className="grid gap-3 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-end">
        <label htmlFor={field} className="grid gap-1 text-xs font-semibold">
          Device name
          <Input
            id={field}
            value={name}
            maxLength={MAX_NAME}
            onChange={(event) => setName(event.target.value)}
          />
        </label>
        <div className="grid justify-items-start gap-1 text-xs font-semibold">
          CPU limit
          <WorkerSelect
            label="CPU limit"
            value={workers}
            max={max}
            onChange={setWorkers}
          />
        </div>
      </div>
      {room && profile && (
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            checked={ranked}
            onChange={(event) => setRanked(event.target.checked)}
            className="size-4 shrink-0 accent-primary"
          />
          Count public work on the all-time leaderboard
        </label>
      )}
      <Button
        type="button"
        size="lg"
        disabled={!validName(name)}
        onClick={() => {
          startBrowserHelper(target, { name, capacity: workers }, ranked)
          showDevices()
        }}
      >
        <PlugsConnectedIcon aria-hidden /> Start helping
      </Button>
      <p className="text-xs text-muted-foreground">
        Keep this tab open. Helping uses CPU and battery, and the GPU when it is
        faster. You can stop anytime.
      </p>
    </div>
  )
}

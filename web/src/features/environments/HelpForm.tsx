import { PlugsConnectedIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useId, useState } from 'react'
import { showDevices } from './guides'
import { startPrivateHelper } from './private-helper'
import { MAX_NAME, MAX_WORKERS, validName } from './protocol'
import { WorkerSelect } from './WorkerSelect'

/** Nothing runs here until the person at this device agrees to a CPU limit. */
export function HelpForm({ origin, host }: { origin: string; host: string }) {
  const field = useId()
  const max = Math.max(
    1,
    Math.min(MAX_WORKERS, navigator.hardwareConcurrency || 1)
  )
  const [name, setName] = useState('My device')
  const [workers, setWorkers] = useState(1)
  return (
    <div className="stone grid min-w-0 gap-3 border bg-card p-3">
      <p className="wrap-anywhere">
        Lend this browser’s CPU to <strong>{host}</strong>. The host sees your
        device name and receives your matches.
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
      <Button
        type="button"
        size="lg"
        disabled={!validName(name)}
        onClick={() => {
          startPrivateHelper(origin, name, workers)
          showDevices()
        }}
      >
        <PlugsConnectedIcon aria-hidden /> Start helping
      </Button>
      <p className="text-xs text-muted-foreground">
        Keep this tab open. Helping uses CPU and battery, and you can stop
        anytime.
      </p>
    </div>
  )
}

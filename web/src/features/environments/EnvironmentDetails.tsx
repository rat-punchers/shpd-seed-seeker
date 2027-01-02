import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useId, useState } from 'react'
import { controller } from './controller'
import { useEnvironment } from './environment-status'
import { type Environment, MAX_NAME, validName } from './protocol'
import { WorkerSelect } from './WorkerSelect'

/** Settings for the device selected on the map. */
export function EnvironmentDetails({ peer }: { peer: Environment }) {
  const { locked } = useEnvironment(peer)
  const field = useId()
  const [name, setName] = useState(peer.name)
  const [confirm, setConfirm] = useState(false)
  const unchanged = name.trim() === peer.name
  function save() {
    if (!locked && !unchanged && validName(name))
      controller.configure(peer, { name })
  }
  return (
    <fieldset
      aria-label="Device settings"
      className="stone grid min-w-0 gap-3 border bg-card p-3"
    >
      <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
        <h4 className="min-w-0 truncate font-semibold">{peer.name}</h4>
        <WorkerSelect
          max={peer.capacity}
          value={peer.workers}
          label={`${peer.name} workers`}
          disabled={locked}
          onChange={(workers) => controller.configure(peer, { workers })}
        />
      </div>
      <label htmlFor={field} className="grid gap-1 text-xs font-semibold">
        Device name
        <span className="flex gap-2">
          <Input
            id={field}
            value={name}
            maxLength={MAX_NAME}
            disabled={locked}
            className="min-w-0 flex-1"
            onChange={(event) => setName(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') save()
            }}
          />
          <Button
            type="button"
            variant="outline"
            disabled={locked || unchanged || !validName(name)}
            onClick={save}
          >
            Rename
          </Button>
        </span>
      </label>
      <div className="flex flex-wrap items-center justify-end gap-2">
        {confirm && (
          <>
            <p className="mr-auto">Disconnect and remove this device?</p>
            <Button
              type="button"
              size="sm"
              variant="outline"
              onClick={() => setConfirm(false)}
            >
              Cancel
            </Button>
          </>
        )}
        <Button
          type="button"
          size="sm"
          variant="destructive"
          disabled={locked}
          onClick={() =>
            confirm
              ? controller.send({ type: 'forget', id: peer.id })
              : setConfirm(true)
          }
        >
          {confirm ? 'Forget device' : 'Forget…'}
        </Button>
      </div>
    </fieldset>
  )
}

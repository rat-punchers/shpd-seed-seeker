import { CpuIcon } from '@phosphor-icons/react'
import { useStore } from '@tanstack/react-store'
import {
  $workerCount,
  maxWorkers,
  setWorkerCount,
} from '../../../app/store/query'
import { SliderRow } from '../sheet/controls'
import { SettingCaption, SettingsDetails } from './parts'

/** How many search workers to spawn; absent on a single-core device. */
export function Performance() {
  const count = useStore($workerCount)
  const ceiling = maxWorkers()
  if (ceiling <= 1) return null
  const workers = Math.min(count, ceiling)
  return (
    <SettingsDetails
      title="Performance"
      icon={<CpuIcon className="text-muted-foreground size-4" />}
      summary={`${workers} worker${workers === 1 ? '' : 's'}`}
    >
      <SliderRow
        label="Workers"
        valueLabel={`${workers} of ${ceiling} cores`}
        min={1}
        max={ceiling}
        value={workers}
        onChange={setWorkerCount}
      />
      <SettingCaption>
        More workers can speed up searches. Use fewer to leave resources for
        other tabs.
      </SettingCaption>
    </SettingsDetails>
  )
}

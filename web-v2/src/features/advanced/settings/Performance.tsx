import { CpuIcon } from '@phosphor-icons/react'
import { useStore } from '@tanstack/react-store'
import {
  $workerCount,
  maxWorkers,
  setWorkerCount,
} from '../../../app/store/query'
import { $gpuStatus } from '../../search/gpu'
import { loadGpu } from '../../search/gpu-control'
import { SliderRow } from '../sheet/controls'
import { GpuSetting } from './GpuSetting'
import { SettingCaption, SettingsDetails } from './parts'

/**
 * How many search workers to spawn, and whether the GPU helps them. A
 * single-core device has no worker count to choose.
 */
export function Performance() {
  const count = useStore($workerCount)
  const showGpu = useStore($gpuStatus, ({ info }) => info.reason !== 'notBuilt')
  const ceiling = maxWorkers()
  if (ceiling <= 1 && !showGpu) return null
  const workers = Math.min(count, ceiling)
  return (
    <SettingsDetails
      title="Performance"
      icon={<CpuIcon className="text-muted-foreground size-4" />}
      summary={`${workers} worker${workers === 1 ? '' : 's'}`}
      onOpenChange={(open) => {
        if (open) loadGpu()
      }}
    >
      {ceiling > 1 ? (
        <>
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
        </>
      ) : null}
      {showGpu ? <GpuSetting /> : null}
    </SettingsDetails>
  )
}

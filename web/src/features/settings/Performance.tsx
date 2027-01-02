import { useStore } from '@tanstack/react-store'
import { useEffect } from 'react'
import { $workerCount, maxWorkers, setWorkerCount } from '../../app/store/query'
import { SettingCaption } from '../advanced/settings/parts'
import { SliderRow } from '../advanced/sheet/controls'
import { loadGpu } from '../search/gpu-control'
import { useSearchRunning } from '../search/use-search-running'
import { GpuSetting } from './GpuSetting'

/**
 * How many search workers to spawn, and whether the GPU helps them. A
 * single-core device has no worker count to choose.
 */
export function Performance() {
  const count = useStore($workerCount)
  const running = useSearchRunning()
  const ceiling = maxWorkers()
  const workers = Math.min(count, ceiling)
  // Name the graphics chip. Nothing downloads for it before this page opens.
  useEffect(loadGpu, [])
  return (
    <>
      {ceiling > 1 ? (
        <div className="grid gap-1 py-4">
          <SliderRow
            label="Workers"
            valueLabel={`${workers} of ${ceiling} cores`}
            min={1}
            max={ceiling}
            value={workers}
            onChange={setWorkerCount}
          />
          <SettingCaption>
            {running
              ? 'Your running search keeps its workers. Pause and resume it to use the new count.'
              : 'More workers can speed up searches. Use fewer to leave resources for other tabs.'}
          </SettingCaption>
        </div>
      ) : null}
      <div className="py-4">
        <GpuSetting />
      </div>
    </>
  )
}

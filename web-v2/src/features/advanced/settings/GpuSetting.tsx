import { Button } from '@seed-seeker/design/ui/button'
import { useStore } from '@tanstack/react-store'
import { $gpuEnabled, setGpuEnabled } from '../../../app/store/query'
import { isSearchActive } from '../../search/coordinator-state'
import { $gpuStatus } from '../../search/gpu'
import { retryGpu } from '../../search/gpu-control'
import { resultsTabsStore } from '../../search/tabs'
import { gpuLine } from './gpu-line'
import { SettingCaption, SettingSwitch } from './parts'

/**
 * Whether searches may use the GPU, and what it does. A browser without
 * WebGPU shows the switch off and disabled; the saved choice stays.
 */
export function GpuSetting() {
  const enabled = useStore($gpuEnabled)
  const status = useStore($gpuStatus)
  const running = useStore(resultsTabsStore, ({ tabs }) =>
    tabs.some(
      ({ search }) =>
        search.sessionId === status.sessionId && isSearchActive(search)
    )
  )
  const available = status.info.state !== 'unavailable'
  const line = gpuLine(status, enabled, running)
  return (
    <div className="flex flex-col gap-1" data-testid="gpu-setting">
      <SettingSwitch
        label="GPU acceleration"
        description="Speeds up searches your graphics chip can help with. Results stay the same."
        checked={available && enabled}
        disabled={!available}
        onChange={setGpuEnabled}
      />
      {line ? (
        // Past the switch, in line with the help text.
        <div className="flex flex-col gap-2 pl-11">
          <SettingCaption>{line.text}</SettingCaption>
          {line.retry ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="w-fit"
              onClick={retryGpu}
            >
              Try Again
            </Button>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}

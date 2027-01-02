import { GearSixIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { useStore } from '@tanstack/react-store'
import { useSummary } from '../features/environments/environment-status'
import { useHelping } from '../features/environments/helping'
import { $mode, closeSettings, openSettings } from './store/mode'
import { preloadWorkspace } from './workspaces'

/** Devices keep working in every workspace, so their count stays in view. */
export function SettingsButton() {
  const open = useStore($mode, (mode) => mode === 'settings')
  const { standalone, ready, summary } = useSummary()
  const helping = useHelping()
  const state = helping
    ? helping.status.error
      ? 'could not help the other device'
      : 'helping another device'
    : standalone
      ? undefined
      : `devices: ${summary}`
  const label = `Settings${state ? ` (${state})` : ''}`
  const preload = () => void preloadWorkspace('settings')
  return (
    <Button
      type="button"
      variant="ghost"
      aria-label={label}
      aria-pressed={open}
      title={label}
      onPointerEnter={preload}
      onFocus={preload}
      onClick={() =>
        open
          ? closeSettings()
          : openSettings(state ? 'environments' : undefined)
      }
      className="relative size-10 px-0 hover:bg-white/10 hover:text-white aria-pressed:bg-white/10 aria-pressed:text-primary"
    >
      <GearSixIcon
        aria-hidden
        className="size-5"
        weight={open ? 'fill' : 'regular'}
      />
      {state && (
        <span
          aria-hidden
          className="absolute top-0.5 right-0.5 grid h-4 min-w-4 place-items-center bg-primary px-1 text-[11px] leading-none font-bold text-primary-foreground tabular-nums"
        >
          {helping ? (helping.status.error ? '!' : '↑') : ready}
        </span>
      )}
    </Button>
  )
}

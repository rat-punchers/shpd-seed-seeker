import { CaretLeftIcon, CaretRightIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Kbd } from '@seed-seeker/design/ui/kbd'

type StepHandler = (delta: number) => void

/** Use aria-disabled to keep keyboard focus at either end of the list. */
function Step({
  next,
  disabled,
  onStep,
}: {
  next?: boolean
  disabled: boolean
  onStep: StepHandler
}) {
  const key = next ? 'J' : 'K'
  const label = next ? 'Next result' : 'Previous result'
  return (
    <Button
      type="button"
      variant="ghost"
      size="sm"
      aria-label={label}
      aria-keyshortcuts={key}
      aria-disabled={disabled}
      title={`${label} (${key})`}
      className="min-w-8 gap-1 px-1.5 aria-disabled:cursor-default aria-disabled:opacity-40 aria-disabled:hover:bg-transparent pointer-coarse:size-10"
      onClick={disabled ? undefined : () => onStep(next ? 1 : -1)}
    >
      {next ? null : <CaretLeftIcon />}
      <Kbd aria-hidden className="hidden @md:pointer-fine:inline-flex">
        {key}
      </Kbd>
      {next ? <CaretRightIcon /> : null}
    </Button>
  )
}

/** The same position and J/K controls in Find and Analyze. */
export function ResultSteps({
  index,
  total,
  label,
  onStep,
}: {
  index: number
  total: number
  label: string
  onStep: StepHandler
}) {
  return (
    <nav aria-label={label} className="flex items-center gap-1">
      <Step disabled={index === 0} onStep={onStep} />
      <span
        aria-live="polite"
        aria-atomic="true"
        className="text-muted-foreground min-w-24 text-center text-sm tabular-nums"
      >
        Result {(index + 1).toLocaleString()} of {total.toLocaleString()}
      </span>
      <Step next disabled={index === total - 1} onStep={onStep} />
    </nav>
  )
}

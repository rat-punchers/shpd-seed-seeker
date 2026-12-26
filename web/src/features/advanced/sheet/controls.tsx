import { MinusIcon, PlusIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Slider } from '@seed-seeker/design/ui/slider'
import {
  ToggleGroup,
  ToggleGroupItem,
} from '@seed-seeker/design/ui/toggle-group'
import { cn } from '@seed-seeker/design/utils'
import type { ReactNode } from 'react'
import type { EditorOption, EditorToggle } from '../../../engine/types'
import { nearestOptionIndex } from '../../query/query'
import { SettingSwitch } from '../settings/parts'

/** A help text under a control, in the core's words. */
export function Caption({ children }: { children: ReactNode }) {
  return (
    <p
      data-slot="caption"
      className="text-muted-foreground text-sm leading-snug"
    >
      {children}
    </p>
  )
}

/** A control under its label. */
export function LabeledControl({
  label,
  children,
}: {
  label: string
  children: ReactNode
}) {
  return (
    <div data-slot="labeled-control" className="flex min-w-0 flex-col gap-1.5">
      <span data-slot="control-label" className="text-sm font-semibold">
        {label}
      </span>
      {children}
    </div>
  )
}

/** A single choice in a short, keyboard-navigable row. */
export function Segmented<T extends string | number | boolean>({
  value,
  options,
  onChange,
  ariaLabel,
  fill,
}: {
  value: T
  options: EditorOption<T>[]
  onChange: (value: T) => void
  ariaLabel: string
  fill?: boolean
}) {
  const index = options.findIndex((option) => option.value === value)
  return (
    <ToggleGroup
      type="single"
      size="sm"
      spacing={1}
      aria-label={ariaLabel}
      value={index < 0 ? '' : String(index)}
      onValueChange={(next) => {
        const option = next === '' ? undefined : options[Number(next)]
        if (option) onChange(option.value)
      }}
      className={cn('segmented max-w-full', fill && 'w-full')}
    >
      {options.map((option, position) => (
        <ToggleGroupItem
          key={String(option.value)}
          value={String(position)}
          className={cn(
            'h-auto min-h-9 cursor-pointer px-2.5 py-1 leading-tight hover:bg-popover/60 max-sm:min-h-10',
            fill && 'min-w-0 flex-1 px-1 whitespace-normal'
          )}
        >
          {option.label}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
}

/** A −/+ stepper with its reading between. */
export function Stepper({
  value,
  min,
  max,
  onChange,
  ariaLabel,
  text,
}: {
  value: number
  min: number
  max: number
  onChange: (value: number) => void
  ariaLabel: string
  /** The reading, in the core's words. */
  text: string
}) {
  return (
    <fieldset
      aria-label={ariaLabel}
      className="stepper inline-flex min-w-0 items-center gap-1 rounded-lg bg-muted p-0.5"
    >
      <Button
        type="button"
        variant="secondary"
        size="icon"
        className="max-sm:size-11"
        aria-label="One fewer"
        disabled={value <= min}
        onClick={() => onChange(value - 1)}
      >
        <MinusIcon />
      </Button>
      <span
        data-slot="stepper-value"
        className="min-w-10 text-center font-pixel text-px-1"
        aria-live="polite"
      >
        {text}
      </span>
      <Button
        type="button"
        variant="secondary"
        size="icon"
        className="max-sm:size-11"
        aria-label="One more"
        disabled={value >= max}
        onClick={() => onChange(value + 1)}
      >
        <PlusIcon />
      </Button>
    </fieldset>
  )
}

/**
 * A range over the given values, or `min`…`max`. A value off the list snaps
 * to the nearest option below.
 */
export function SliderRow({
  label,
  valueLabel,
  ariaLabel = label,
  value,
  onChange,
  ...scale
}: {
  label: string
  /** The value in words; leave it out when `label` already says it. */
  valueLabel?: string
  /** The range input's name, when `label` changes with the value. */
  ariaLabel?: string
  value: number
  onChange: (value: number) => void
} & (
  | { values: readonly number[]; min?: undefined; max?: undefined }
  | { values?: undefined; min: number; max: number }
)) {
  const options =
    scale.values ??
    Array.from(
      { length: scale.max - scale.min + 1 },
      (_, index) => scale.min + index
    )
  const index = nearestOptionIndex(options, value)
  return (
    <div data-slot="slider" className="flex flex-col gap-1">
      <div className="flex flex-wrap items-baseline justify-between gap-x-2 gap-y-0.5 text-sm">
        <span>{label}</span>
        {valueLabel !== undefined ? (
          <span className="text-primary font-semibold tabular-nums">
            {valueLabel}
          </span>
        ) : null}
      </div>
      <Slider
        className="min-h-6 cursor-pointer max-sm:min-h-9"
        min={0}
        max={options.length - 1}
        step={1}
        value={[index]}
        thumbProps={{
          'aria-label': ariaLabel,
          'aria-valuetext': String(options[index]),
        }}
        onValueChange={([position]) => {
          const next = options[position ?? index]
          if (next !== undefined && next !== value) onChange(next)
        }}
      />
    </div>
  )
}

export { SettingSwitch as SwitchRow }

/** A check box the core words, with its help text under it whenever it shows. */
export function CheckBox({
  control,
  onChange,
}: {
  control: EditorToggle
  onChange: (value: boolean) => void
}) {
  return (
    <SettingSwitch
      label={control.label}
      checked={control.value}
      onChange={onChange}
      description={control.caption ?? undefined}
    />
  )
}

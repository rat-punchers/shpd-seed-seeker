import { CalendarBlankIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useId, useState } from 'react'
import {
  canonicalDays,
  formatScheduleSummary,
  SCHEDULE_DAY_LABELS,
  SCHEDULE_DAYS,
  type ScheduleDay,
  type VolunteerSchedule,
  validateSchedule,
  WEEKDAYS,
  WEEKENDS,
} from './volunteer-schedule'

const presets = [
  ['Every day', SCHEDULE_DAYS],
  ['Weekdays', WEEKDAYS],
  ['Weekends', WEEKENDS],
] as const

export function VolunteerScheduleEditor({
  value,
  onChange,
  compact = false,
  onValidityChange,
}: {
  value: VolunteerSchedule
  onChange: (next: VolunteerSchedule) => void
  compact?: boolean
  onValidityChange?: (valid: boolean) => void
}) {
  // Keep partial edits out of the live schedule until they form a valid window.
  const id = useId()
  const [incomplete, setIncomplete] = useState<VolunteerSchedule>()
  const draft = incomplete ?? value
  const { enabled, days, start, end } = draft
  const error = validateSchedule(draft)

  function update(next: VolunteerSchedule) {
    const valid = !validateSchedule(next)
    setIncomplete(valid ? undefined : next)
    onValidityChange?.(valid)
    if (valid) onChange(next)
  }

  function toggle(day: ScheduleDay) {
    const next = days.includes(day)
      ? days.filter((d) => d !== day)
      : [...days, day]
    update({ ...draft, days: canonicalDays(next) })
  }

  return (
    <div className={compact ? 'guild-schedule gap-2' : 'guild-schedule gap-3'}>
      <label className="flex items-center gap-2 font-semibold">
        <CalendarBlankIcon
          className="size-5 text-primary"
          weight="duotone"
          aria-hidden
        />
        Limit to a schedule
        <input
          type="checkbox"
          checked={enabled}
          onChange={(event) =>
            update({ ...value, enabled: event.target.checked })
          }
          className="ml-auto size-4 shrink-0 accent-primary"
        />
      </label>
      {enabled && (
        <>
          <div className="grid grid-cols-3 gap-1">
            {presets.map(([label, selection]) => (
              <Button
                key={label}
                type="button"
                size="sm"
                variant="outline"
                className="px-0 text-xs"
                onClick={() => update({ ...draft, days: [...selection] })}
              >
                {label}
              </Button>
            ))}
          </div>
          <div className="grid grid-cols-7 gap-1">
            {SCHEDULE_DAYS.map((day) => {
              const selected = days.includes(day)
              return (
                <Button
                  key={day}
                  type="button"
                  size="sm"
                  variant={selected ? 'default' : 'outline'}
                  className="px-0 text-xs"
                  aria-pressed={selected}
                  onClick={() => toggle(day)}
                >
                  {SCHEDULE_DAY_LABELS[day]}
                </Button>
              )
            })}
          </div>
          <div className="guild-times">
            {(['start', 'end'] as const).map((field) => (
              <label
                key={field}
                htmlFor={`${id}-${field}`}
                className="grid min-w-0 gap-1"
              >
                {field === 'start' ? 'Start' : 'End'}
                <Input
                  id={`${id}-${field}`}
                  type="time"
                  className="px-1.5 tabular-nums"
                  required
                  value={draft[field]}
                  onChange={(event) =>
                    update({ ...draft, [field]: event.target.value })
                  }
                />
              </label>
            ))}
          </div>
          <p className="text-muted-foreground">
            Local device time.
            {start &&
              end &&
              start > end &&
              ' Crosses midnight into the next morning.'}
            {start && start === end && ' All day on selected days.'}
          </p>
          {error ? (
            <p role="alert" className="text-[#ffbd85]">
              {error}
            </p>
          ) : (
            <p className="font-medium text-primary tabular-nums">
              {formatScheduleSummary(draft)}
            </p>
          )}
        </>
      )}
    </div>
  )
}

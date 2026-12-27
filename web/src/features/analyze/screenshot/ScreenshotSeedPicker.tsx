import { ArrowCounterClockwiseIcon } from '@phosphor-icons/react'
import { Badge } from '@seed-seeker/design/ui/badge'
import { Button } from '@seed-seeker/design/ui/button'
import {
  DialogClose,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import { $sessions, MAX_OPEN_SEEDS, sessionIdFor } from '../sessions'
import type { ScreenshotSeed } from './seed-ocr/read-image'
import {
  correctedCode,
  initialChoice,
  reviewChoices,
  type SeedChoice,
} from './selection'
import { analyzeScreenshotSeeds } from './store'

function SeedRow({
  choice,
  index,
  open,
  error,
  onChange,
}: {
  choice: SeedChoice
  index: number
  open: boolean
  error?: string
  onChange: (change: Partial<Pick<SeedChoice, 'selected' | 'text'>>) => void
}) {
  const { code, text, preview, selected } = choice
  const id = `screenshot-seed-${code}`
  return (
    <li className="grid grid-cols-[auto_minmax(0,1fr)] items-center py-2 has-checked:bg-accent/25">
      <label
        htmlFor={id}
        className="flex min-h-11 cursor-pointer items-center justify-center px-3"
      >
        <input
          type="checkbox"
          id={id}
          checked={selected}
          className="size-5 cursor-pointer accent-primary focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
          aria-label={`Include seed ${index}, read as ${code}`}
          onChange={(event) => onChange({ selected: event.target.checked })}
        />
      </label>
      <div className="flex min-w-0 flex-col gap-1.5 pr-2 sm:grid sm:grid-cols-2 sm:items-center sm:gap-x-3">
        <div className="flex items-center gap-1.5">
          <Input
            aria-label={`Seed code ${index}`}
            aria-invalid={!!error}
            aria-describedby={error ? `${id}-error` : undefined}
            className="max-w-44 px-2 font-mono text-base uppercase"
            autoCapitalize="characters"
            autoComplete="off"
            autoCorrect="off"
            spellCheck={false}
            disabled={!selected}
            value={text}
            onChange={(event) => onChange({ text: event.target.value })}
            onBlur={() => onChange({ text: correctedCode(text) ?? text })}
          />
          {text !== code ? (
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label={`Restore ${code}`}
              title={`Restore ${code}`}
              onClick={() => onChange({ text: code })}
            >
              <ArrowCounterClockwiseIcon />
            </Button>
          ) : null}
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {preview ? (
            <label htmlFor={id} className="max-w-full cursor-pointer">
              <img
                src={preview}
                alt={`${code} as shown in the screenshot`}
                className="h-9 w-auto max-w-full object-contain object-left"
              />
            </label>
          ) : null}
          {open ? <Badge variant="secondary">Open</Badge> : null}
        </div>
        {error ? (
          <p
            id={`${id}-error`}
            className="text-sm text-destructive sm:col-span-full"
          >
            {error}
          </p>
        ) : null}
      </div>
    </li>
  )
}

export function ScreenshotSeedPicker({ seeds }: { seeds: ScreenshotSeed[] }) {
  const sessions = useStore($sessions)
  const [choices, setChoices] = useState(() => seeds.map(initialChoice))
  const { chosen, errors } = reviewChoices(choices)
  const openIds = new Set(sessions.map((session) => session.id))
  const isOpen = (code?: string) => !!code && openIds.has(sessionIdFor(code))
  const selected = choices.filter((choice) => choice.selected).length
  const newTabs = chosen.filter((code) => !isOpen(code)).length
  const tooMany = selected > MAX_OPEN_SEEDS
  const canAnalyze = selected > 0 && !tooMany && errors.size === 0
  const all = selected === choices.length

  return (
    <>
      <DialogHeader>
        <DialogTitle aria-live="polite">
          {seeds.length === 1 ? 'Seed found' : `${seeds.length} seeds found`}
        </DialogTitle>
        <DialogDescription>
          Check {seeds.length === 1 ? 'the code' : 'each code'} against the
          screenshot. You can edit any misread letters.
        </DialogDescription>
      </DialogHeader>
      <form
        className="flex min-h-0 flex-col gap-3"
        onSubmit={(event) => {
          event.preventDefault()
          if (canAnalyze) void analyzeScreenshotSeeds(chosen)
        }}
      >
        {choices.length > 1 ? (
          <div className="flex items-center justify-between">
            <span className="text-muted-foreground tabular-nums" role="status">
              {selected} of {choices.length} selected
            </span>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() =>
                setChoices((current) =>
                  current.map((choice) => ({ ...choice, selected: !all }))
                )
              }
            >
              {all ? 'Clear selection' : 'Select all'}
            </Button>
          </div>
        ) : null}
        <ul
          aria-label="Scanned seeds"
          className="max-h-[50svh] min-h-24 divide-y overflow-y-auto overscroll-contain border-y sm:min-h-16"
        >
          {choices.map((choice, index) => (
            <SeedRow
              key={choice.code}
              choice={choice}
              index={index + 1}
              open={isOpen(correctedCode(choice.text))}
              error={errors.get(choice.code)}
              onChange={(change) =>
                setChoices((current) =>
                  current.map((row) =>
                    row.code === choice.code ? { ...row, ...change } : row
                  )
                )
              }
            />
          ))}
        </ul>
        {tooMany ? (
          <p role="alert" className="text-destructive">
            Choose up to {MAX_OPEN_SEEDS} seeds at once.
          </p>
        ) : canAnalyze && openIds.size + newTabs > MAX_OPEN_SEEDS ? (
          <p role="status" className="text-warning">
            The oldest tabs will close to keep {MAX_OPEN_SEEDS} open.
          </p>
        ) : null}
        <DialogFooter className="grid grid-cols-[auto_minmax(0,1fr)] sm:flex">
          <DialogClose asChild>
            <Button type="button" variant="outline" className="max-sm:h-11">
              Cancel
            </Button>
          </DialogClose>
          <Button type="submit" className="max-sm:h-11" disabled={!canAnalyze}>
            {selected > 1 ? `Analyze ${selected} seeds` : 'Analyze seed'}
          </Button>
        </DialogFooter>
      </form>
    </>
  )
}

import { CalendarBlankIcon, CaretDownIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { FieldLabel } from '@seed-seeker/design/ui/field'
import { Input } from '@seed-seeker/design/ui/input'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@seed-seeker/design/ui/popover'
import { useState } from 'react'
import { openSeed } from './sessions'

// The game rolls over at midnight UTC. Read the clock when the user acts.
function today() {
  return new Date().toISOString().slice(0, 10)
}

/** Both shortcuts open a daily without disturbing a partially typed code. */
export function DailyRunPicker() {
  const [open, setOpen] = useState(false)
  return (
    <div className="flex flex-wrap gap-2">
      <Button
        type="button"
        variant="outline"
        className="h-11 flex-1 sm:flex-none"
        onClick={() => void openSeed({ seed: today() })}
      >
        <CalendarBlankIcon aria-hidden />
        Today (UTC)
      </Button>
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger asChild>
          <Button
            type="button"
            variant="outline"
            className="h-11 flex-1 sm:flex-none"
          >
            Choose date
            <CaretDownIcon aria-hidden />
          </Button>
        </PopoverTrigger>
        <PopoverContent
          align="end"
          aria-label="Choose a daily run"
          className="max-w-[calc(100vw-2rem)]"
          collisionPadding={12}
        >
          <form
            className="flex flex-col gap-3"
            onSubmit={(event) => {
              event.preventDefault()
              const seed = new FormData(event.currentTarget).get('date')
              if (typeof seed !== 'string' || !seed) return
              setOpen(false)
              void openSeed({ seed })
            }}
          >
            <FieldLabel htmlFor="daily-date">Daily run date (UTC)</FieldLabel>
            <Input
              type="date"
              id="daily-date"
              name="date"
              min="1970-01-01"
              max="9999-12-31"
              defaultValue={today()}
              required
              className="h-10 text-base"
            />
            <Button type="submit">Analyze date</Button>
          </form>
        </PopoverContent>
      </Popover>
    </div>
  )
}

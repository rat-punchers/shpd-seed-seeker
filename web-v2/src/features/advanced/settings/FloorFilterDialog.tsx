import { regionOf } from '@seed-seeker/design/lib/regions'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@seed-seeker/design/ui/dialog'
import { Field, FieldLabel } from '@seed-seeker/design/ui/field'
import {
  NativeSelect,
  NativeSelectOption,
} from '@seed-seeker/design/ui/native-select'
import { useStore } from '@tanstack/react-store'
import { type ReactElement, useId, useRef, useState } from 'react'
import { $query } from '../../../app/store/query'
import type { FloorRequirement } from '../../../engine/types'
import { FEELINGS } from '../../../shared/game/floor-requirements'
import { FloorStairs } from '../../../shared/ui/FloorStairs'
import { saveFloorRequirement } from './edit'
import { RoomPicker } from './RoomPicker'

interface FilterProps {
  floor?: FloorRequirement
  depths: readonly number[]
}

/** Edits stay local until Save. An omitted feeling allows any, including normal. */
function FilterForm({
  floor,
  depths,
  initial,
  onSave,
}: FilterProps & {
  initial: number
  onSave: () => void
}) {
  const maxDepth = useStore($query, (query) => query.maxDepth)
  const id = useId()
  const [depth, setDepth] = useState(initial)
  const [feeling, setFeeling] = useState(floor?.feeling)
  const [rooms, setRooms] = useState(() => [...new Set(floor?.rooms)])
  const [otherRooms, setOtherRooms] = useState(() => [
    ...new Set(floor?.any_rooms),
  ])
  const savedDepth = useRef<number | null>(null)
  const [error, setError] = useState(false)
  const empty = !feeling && !rooms.length && !otherRooms.length
  // The engine never rolls a special feeling on the first floor.
  const invalidFeeling =
    depth === 1 && feeling !== undefined && feeling !== 'none'
  const canSave = !empty && !invalidFeeling

  function save() {
    const filter: FloorRequirement = { depth }
    if (feeling) filter.feeling = feeling
    if (rooms.length) filter.rooms = rooms
    if (otherRooms.length) filter.any_rooms = otherRooms
    if (!saveFloorRequirement(filter, floor?.depth)) {
      setError(true)
      return
    }
    savedDepth.current = depth
    onSave()
  }

  return (
    <DialogContent
      className="flex max-h-[calc(100dvh-2rem)] flex-col gap-0 overflow-hidden p-0 sm:max-w-lg"
      onCloseAutoFocus={(event) => {
        // Editing the floor can replace the original trigger entirely.
        if (savedDepth.current === null) return
        const target = document.querySelector<HTMLElement>(
          `[data-floor-choice="${savedDepth.current}"]`
        )
        if (target) {
          event.preventDefault()
          target.focus()
        }
      }}
      onKeyDown={(event) => {
        if (!(event.ctrlKey || event.metaKey) || event.key !== 'Enter') return
        event.stopPropagation()
        if (
          event.target instanceof Element &&
          event.target.closest('[role="dialog"]') !== event.currentTarget
        )
          return
        event.preventDefault()
        if (!event.repeat && !event.nativeEvent.isComposing && canSave) save()
      }}
    >
      <DialogHeader className="bg-card shrink-0 flex-row items-center gap-3 border-b py-3 pr-14 pl-4 sm:py-4 sm:pl-5">
        <span aria-hidden className="grid size-11 shrink-0 place-items-center">
          <FloorStairs feeling={feeling} />
        </span>
        <div className="flex flex-col gap-1">
          <DialogTitle>
            {floor ? 'Edit floor filter' : 'Add floor filter'}
          </DialogTitle>
          <DialogDescription>
            Pick a feeling, rooms, or both on one floor. Available rooms vary by
            region.
          </DialogDescription>
        </div>
      </DialogHeader>
      <div className="flex min-h-0 flex-col gap-4 overflow-y-auto overscroll-contain p-4 sm:p-5">
        <div className="grid grid-cols-1 gap-3 min-[420px]:grid-cols-[1.25fr_1fr]">
          <Field>
            <FieldLabel htmlFor={`${id}-depth`}>Floor</FieldLabel>
            <NativeSelect
              id={`${id}-depth`}
              className="min-w-0 [&_select]:min-h-11 max-sm:[&_select]:text-base"
              value={depth}
              onChange={(event) => {
                setDepth(Number(event.target.value))
                setError(false)
              }}
            >
              {depths.map((value) => (
                <NativeSelectOption key={value} value={value}>
                  {value} · {regionOf(value).name}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          </Field>
          <Field>
            <FieldLabel htmlFor={`${id}-feeling`}>Feeling</FieldLabel>
            <NativeSelect
              id={`${id}-feeling`}
              className="min-w-0 [&_select]:min-h-11 max-sm:[&_select]:text-base"
              value={feeling ?? ''}
              aria-invalid={invalidFeeling || undefined}
              onChange={(event) =>
                setFeeling(
                  FEELINGS.find((value) => value === event.target.value)
                )
              }
            >
              <NativeSelectOption value="">Any</NativeSelectOption>
              {FEELINGS.map((value) => (
                <NativeSelectOption key={value} value={value}>
                  {value === 'none'
                    ? 'Normal'
                    : value.charAt(0).toUpperCase() + value.slice(1)}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          </Field>
        </div>
        {invalidFeeling ? (
          <p role="alert" className="text-destructive text-sm">
            Floor 1 is always normal. Choose a later floor for a special
            feeling.
          </p>
        ) : depth > maxDepth ? (
          <p role="status" className="text-muted-foreground text-sm">
            Saving will raise the floor limit from {maxDepth} to {depth}.
          </p>
        ) : null}
        <RoomPicker
          label="All of these rooms"
          rooms={rooms}
          onChange={setRooms}
        />
        <RoomPicker
          label="At least one of these rooms"
          rooms={otherRooms}
          onChange={setOtherRooms}
        />
        {error ? (
          <p role="alert" className="text-destructive text-sm">
            This floor already has a filter. Choose another floor.
          </p>
        ) : null}
      </div>
      <DialogFooter className="bg-card shrink-0 flex-row justify-end border-t px-4 py-3 sm:px-5">
        <DialogClose asChild>
          <Button type="button" variant="ghost" className="h-11 sm:h-10">
            Cancel
          </Button>
        </DialogClose>
        <Button
          type="button"
          className="h-11 sm:h-10"
          disabled={!canSave}
          aria-keyshortcuts="Control+Enter Meta+Enter"
          onClick={save}
        >
          {floor ? 'Save changes' : 'Add filter'}
        </Button>
      </DialogFooter>
    </DialogContent>
  )
}

/** Rebuild the draft on each open, including after a cancelled edit. */
export function FloorFilterDialog({
  floor,
  depths,
  children,
}: FilterProps & { children: ReactElement }) {
  const [open, setOpen] = useState(false)
  const initial =
    floor?.depth ?? depths.find((depth) => depth !== 1) ?? depths[0]
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>{children}</DialogTrigger>
      {open && initial !== undefined ? (
        <FilterForm
          floor={floor}
          depths={depths}
          initial={initial}
          onSave={() => setOpen(false)}
        />
      ) : null}
    </Dialog>
  )
}

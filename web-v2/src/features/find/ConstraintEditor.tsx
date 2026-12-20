import { PencilSimpleIcon, PlusIcon, TrashIcon } from '@phosphor-icons/react'
import { regionOf } from '@seed-seeker/design/lib/regions'
import { tierClass } from '@seed-seeker/design/spd/item-slot'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Field,
  FieldGroup,
  FieldLegend,
  FieldSet,
} from '@seed-seeker/design/ui/field'
import { useLayoutEffect, useRef } from 'react'
import { requirementArt } from '../../shared/sprites/requirement-art'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import { ItemPicker } from './ItemPicker'
import { QuickSearch } from './QuickSearch'
import type { SimpleQuery } from './simple'
import {
  MAX_SIMPLE_ROWS,
  newRowDepth,
  removeSimpleRow,
  rowDepth,
  saveSimpleRow,
} from './simple-edit'
import { choiceFor, type ItemChoice } from './simple-items'

/** A few one-tap starts. They use the same floor as the item picker. */
function QuickPicks({
  depth,
  disabled,
  onPick,
}: {
  depth: number
  disabled: boolean
  onPick: (choice: ItemChoice) => void
}) {
  const picks = [
    choiceFor('ring', 'ring_wealth'),
    choiceFor('wand', 'wand_frost'),
    choiceFor('armor'),
  ]
  return (
    <section aria-label="Quick picks" className="mt-3 border-t pt-3">
      <div className="mb-1 flex items-baseline justify-between gap-2">
        <h3 className="text-sm font-semibold">Quick picks</h3>
        <span className="text-muted-foreground text-xs">By floor {depth}</span>
      </div>
      {picks.map((choice) => (
        <Button
          type="button"
          key={choice.value}
          variant="ghost"
          className="h-12 w-full justify-start gap-3 px-2"
          aria-label={`Add ${choice.label} by floor ${depth}`}
          disabled={disabled}
          onClick={() => onPick(choice)}
        >
          <ItemSprite art={requirementArt(choice)} />
          {choice.label}
          <PlusIcon className="text-muted-foreground ml-auto" />
        </Button>
      ))}
    </section>
  )
}

/** Fast item searches, with each row's upgrade and floor in plain sight. */
export function ConstraintEditor({
  simple,
  running,
}: {
  simple: SimpleQuery
  running: boolean
}) {
  const rows = simple.constraints
  const nextDepth = newRowDepth(simple)
  const atLimit = rows.length >= MAX_SIMPLE_ROWS
  const field = useRef<HTMLFieldSetElement>(null)
  const focusIndex = useRef<number | null>(null)

  // Return focus to a surviving row when a shortcut or delete button vanishes.
  useLayoutEffect(() => {
    if (focusIndex.current === null) return
    const index = Math.min(focusIndex.current, rows.length - 1)
    field.current
      ?.querySelector<HTMLButtonElement>(`[data-item-index="${index}"]`)
      ?.focus()
    focusIndex.current = null
  }, [rows])

  return (
    <FieldSet
      ref={field}
      className="min-w-0"
      data-disabled={running || undefined}
    >
      <FieldLegend
        variant="label"
        className={rows.length ? 'font-pixel text-px-1 font-normal' : 'sr-only'}
      >
        Items
        {rows.length > 0 ? (
          <span className="text-muted-foreground ml-2 font-normal tabular-nums">
            {rows.length}
          </span>
        ) : null}
      </FieldLegend>
      <FieldGroup className="gap-2">
        {rows.map((row, index) => {
          const number = index + 1
          const depth = rowDepth(simple, row)
          const name = choiceFor(row.kind, row.item).label
          const level = row.minUpgrade
          const suffix = level === undefined ? '' : `, at least +${level}`
          const description = `${name}${suffix}, by floor ${depth}`
          return (
            <Field
              key={row.key}
              data-disabled={running || undefined}
              orientation="horizontal"
              className="gap-1"
            >
              <ItemPicker row={row} number={number} depth={depth}>
                <button
                  type="button"
                  title={`Edit ${description}`}
                  data-item-index={index}
                  disabled={running}
                  className="bg-card hover:bg-accent focus-visible:ring-ring flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 rounded-lg p-2 text-left outline-none focus-visible:ring-2 disabled:cursor-default disabled:opacity-60"
                >
                  <span className="sr-only">Item {number}, </span>
                  <ItemSprite art={requirementArt(row)} />
                  <span className="min-w-0 flex-1">
                    <span className="block font-pixel text-px-1">{name}</span>
                    <span className="text-muted-foreground flex flex-wrap items-center gap-x-2 text-xs tabular-nums">
                      <span className="inline-flex items-center gap-1.5">
                        <span className={`size-2 ${regionOf(depth).fill}`} />
                        By floor {depth}
                      </span>
                      {level !== undefined ? (
                        <span className={tierClass(level)}>
                          At least +{level}
                        </span>
                      ) : null}
                    </span>
                  </span>
                  <PencilSimpleIcon className="text-muted-foreground size-4 shrink-0" />
                </button>
              </ItemPicker>
              <Button
                type="button"
                size="icon"
                variant="ghost"
                className="text-muted-foreground hover:bg-destructive/10 hover:text-destructive pointer-coarse:size-11"
                disabled={running}
                onClick={() => {
                  focusIndex.current = index
                  removeSimpleRow(row.key)
                }}
                aria-label={`Remove item ${number}`}
                aria-description={name}
                title={`Remove ${name}`}
              >
                <TrashIcon />
              </Button>
            </Field>
          )
        })}
        <div className="flex min-w-0 items-center gap-2">
          {!atLimit ? <QuickSearch /> : null}
          <ItemPicker number={rows.length + 1} depth={nextDepth}>
            <Button
              type="button"
              variant="secondary"
              disabled={running || atLimit}
              data-item-index={-1}
              className={atLimit ? 'hidden' : 'h-12 min-w-12 gap-1.5 px-3.5'}
              aria-label="Add item"
              title="Choose an item, upgrade and floor"
            >
              <PlusIcon weight="bold" />{' '}
              <span className="max-sm:sr-only">Add item</span>
            </Button>
          </ItemPicker>
        </div>
        {atLimit ? (
          <p className="text-muted-foreground text-sm">
            Simple supports up to {MAX_SIMPLE_ROWS} items. Switch to Advanced to
            add more.
          </p>
        ) : null}
        {rows.length === 0 ? (
          <QuickPicks
            depth={nextDepth}
            disabled={running}
            onPick={(choice) => {
              focusIndex.current = 0
              saveSimpleRow(choice, nextDepth)
            }}
          />
        ) : null}
      </FieldGroup>
    </FieldSet>
  )
}

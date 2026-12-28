import {
  MagnifyingGlassIcon,
  PencilSimpleIcon,
  XIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Combobox,
  ComboboxCollection,
  ComboboxEmpty,
  ComboboxGroup,
  ComboboxInput,
  ComboboxItem,
  ComboboxLabel,
  ComboboxList,
} from '@seed-seeker/design/ui/combobox'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogTitle,
  DialogTrigger,
} from '@seed-seeker/design/ui/dialog'
import { InputGroupAddon } from '@seed-seeker/design/ui/input-group'
import {
  ToggleGroup,
  ToggleGroupItem,
} from '@seed-seeker/design/ui/toggle-group'
import {
  type ReactElement,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { requirementArt } from '../../shared/sprites/requirement-art'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import { RowLimits } from './RowLimits'
import type { SimpleConstraint } from './simple'
import { keptUpgrade, saveSimpleRow } from './simple-edit'
import {
  choiceFor,
  ITEM_CATEGORIES,
  type ItemChoice,
  type ItemChoiceGroup,
  itemChoiceGroups,
  kindLabel,
  matchesItem,
  upgradeLevels,
} from './simple-items'

interface PickerProps {
  row?: SimpleConstraint
  number: number
  depth: number
}

function ChoiceList({
  number,
  onPick,
}: {
  number: number
  onPick: (choice: ItemChoice) => void
}) {
  const [category, setCategory] = useState('all')
  const [query, setQuery] = useState('')
  const groups = useMemo(() => itemChoiceGroups(category), [category])
  const search = useRef<HTMLInputElement>(null)
  useLayoutEffect(() => {
    // Touch users can browse without the keyboard covering the list.
    if (!window.matchMedia('(pointer: coarse)').matches) search.current?.focus()
  }, [])

  return (
    <Combobox<ItemChoice>
      inline
      open
      autoHighlight
      items={groups}
      filter={matchesItem}
      inputValue={query}
      onInputValueChange={setQuery}
      onValueChange={(next) => {
        if (next) onPick(next)
      }}
    >
      <div className="flex h-[min(30rem,65dvh)] min-h-0 flex-col">
        <ComboboxInput
          ref={search}
          showTrigger={false}
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="none"
          spellCheck={false}
          placeholder="Search by name, type or tier"
          aria-label={`Search item ${number}`}
          className="mx-4 h-10 shrink-0 max-sm:[&_input]:text-base"
        >
          <InputGroupAddon>
            <MagnifyingGlassIcon aria-hidden />
          </InputGroupAddon>
          {query ? (
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              aria-label="Clear filter"
              onClick={() => {
                setQuery('')
                search.current?.focus()
              }}
            >
              <XIcon aria-hidden />
            </Button>
          ) : null}
        </ComboboxInput>
        <ToggleGroup
          type="single"
          size="sm"
          spacing={1}
          aria-label="Item category"
          value={category}
          onValueChange={(value) => {
            if (value) setCategory(value)
          }}
          className="mx-4 my-2 w-auto flex-wrap"
        >
          {ITEM_CATEGORIES.map((kind) => (
            <ToggleGroupItem
              key={kind}
              value={kind}
              className="min-w-0 flex-auto px-1.5 text-sm pointer-coarse:h-10"
            >
              {kind === 'all' ? 'All' : kindLabel(kind)}
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
        <ComboboxEmpty className="flex px-4 empty:p-0">
          No matching items. Try another category or a shorter name.
        </ComboboxEmpty>
        <ComboboxList
          key={category}
          className="max-h-none min-h-0 flex-1 scroll-pt-8 border-t px-2 pb-2"
        >
          {(group: ItemChoiceGroup) => (
            <ComboboxGroup key={group.value} items={group.items}>
              <ComboboxLabel className="bg-popover sticky top-0 z-10 py-1.5 text-xs font-semibold">
                {group.value}
              </ComboboxLabel>
              <ComboboxCollection>
                {(entry: ItemChoice) => (
                  <ComboboxItem
                    key={entry.value}
                    value={entry}
                    className="min-h-11 cursor-pointer gap-3 py-1"
                  >
                    <ItemSprite art={requirementArt(entry)} />
                    {entry.label}
                  </ComboboxItem>
                )}
              </ComboboxCollection>
            </ComboboxGroup>
          )}
        </ComboboxList>
      </div>
    </Combobox>
  )
}

/** Mounted for one edit only. Dismissing the dialog discards the draft. */
function PickerDraft({ row, number, depth: initialDepth }: PickerProps) {
  const [choosing, setChoosing] = useState(!row)
  const [choice, setChoice] = useState(() =>
    row ? choiceFor(row.kind, row.item) : undefined
  )
  const [depth, setDepth] = useState(initialDepth)
  const [upgrade, setUpgrade] = useState(row?.minUpgrade)
  const change = useRef<HTMLButtonElement>(null)
  useLayoutEffect(() => {
    if (!choosing) change.current?.focus()
  }, [choosing])

  return (
    <>
      <DialogTitle className="shrink-0 px-4 pt-4 short-phone:pt-2">
        {row ? `Edit item ${number}` : 'Add item'}
      </DialogTitle>
      {choosing || !choice ? (
        <ChoiceList
          number={number}
          onPick={(picked) => {
            setChoice(picked)
            setUpgrade(keptUpgrade(picked, upgrade))
            setChoosing(false)
          }}
        />
      ) : (
        <div className="flex min-h-0 flex-col gap-5 short-phone:gap-2 overflow-y-auto overscroll-contain px-4 py-1">
          <button
            type="button"
            ref={change}
            className="bg-muted hover:bg-accent focus-visible:ring-ring flex w-full shrink-0 cursor-pointer items-center gap-3 rounded-sm border p-2 text-left font-semibold outline-none focus-visible:ring-2"
            onClick={() => setChoosing(true)}
          >
            <ItemSprite art={requirementArt(choice)} />
            <span className="min-w-0 flex-1">{choice.label}</span>
            <span className="text-primary flex shrink-0 items-center gap-1">
              <PencilSimpleIcon /> Change
            </span>
          </button>
          <RowLimits
            number={number}
            levels={upgradeLevels(choice.kind, choice.item)}
            minUpgrade={upgrade}
            depth={depth}
            onUpgrade={setUpgrade}
            onDepth={setDepth}
          />
        </div>
      )}
      <div className="flex shrink-0 items-center justify-end gap-2 border-t p-3 short-phone:p-2">
        {choosing && choice ? (
          <Button
            type="button"
            variant="outline"
            onClick={() => setChoosing(false)}
          >
            Back
          </Button>
        ) : (
          <DialogClose asChild>
            <Button type="button" variant="outline">
              Cancel
            </Button>
          </DialogClose>
        )}
        {!choosing && choice ? (
          <DialogClose asChild>
            <Button
              type="button"
              className="min-w-24 pointer-coarse:h-11"
              onClick={() => saveSimpleRow(choice, depth, upgrade, row?.key)}
            >
              {row ? 'Save changes' : 'Add item'}
            </Button>
          </DialogClose>
        ) : null}
      </div>
    </>
  )
}

/** Add opens the catalog. Editing goes straight to the current item's limits. */
export function ItemPicker({
  children,
  ...props
}: PickerProps & { children: ReactElement }) {
  return (
    <Dialog>
      <DialogTrigger asChild>{children}</DialogTrigger>
      <DialogContent
        showCloseButton={false}
        aria-describedby={undefined}
        onOpenAutoFocus={(event) => {
          if (window.matchMedia('(pointer: coarse)').matches && !props.row) {
            event.preventDefault()
            if (event.target instanceof HTMLElement) event.target.focus()
          }
        }}
        className="flex max-h-[calc(100dvh-1rem)] max-w-[calc(100%-1rem)] flex-col gap-3 short-phone:gap-1 overflow-hidden p-0 sm:max-w-[33rem]"
      >
        <PickerDraft {...props} />
      </DialogContent>
    </Dialog>
  )
}

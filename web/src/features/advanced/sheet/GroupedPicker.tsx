import {
  CaretDownIcon,
  MagnifyingGlassIcon,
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
  DialogContent,
  DialogTitle,
  DialogTrigger,
} from '@seed-seeker/design/ui/dialog'
import { InputGroupAddon } from '@seed-seeker/design/ui/input-group'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@seed-seeker/design/ui/popover'
import { type ReactNode, useId, useMemo, useRef, useState } from 'react'
import { useMediaQuery } from '../../../shared/ui/use-media-query'
import {
  type PickerEntry,
  type PickerGroup,
  pickerFilter,
} from './picker-filter'

export type { PickerEntry, PickerGroup }

const sameEntry = (a: PickerEntry, b: PickerEntry) => a.value === b.value

interface GroupedPickerProps<T extends PickerEntry> {
  /** The trigger's and the search field's accessible name. */
  label: string
  /** What the closed trigger shows. */
  face: ReactNode
  groups: () => PickerGroup<T>[]
  /** The checked entries: one, several, or none. */
  value: (groups: PickerGroup<T>[]) => T | T[] | null
  icon?: (entry: T) => ReactNode
  /** The family being browsed, also searchable alongside each item's label. */
  category?: string
  searchPlaceholder: string
  emptyText: string
  /** Entries that toggle in place, leaving the list open for more. */
  keepOpen?: (entry: T) => boolean
  /** The entry the user checked or unchecked. */
  onPick: (entry: T) => void
}

interface OpenPicker<T extends PickerEntry> {
  items: PickerGroup<T>[]
  initialQuery: string
}

/** The field and list live together so filtering never outlives the picker. */
function PickerList<T extends PickerEntry>({
  label,
  items,
  initialQuery,
  value,
  icon,
  category,
  searchPlaceholder,
  emptyText,
  keepOpen,
  onPick,
  close,
}: GroupedPickerProps<T> & OpenPicker<T> & { close: () => void }) {
  const [query, setQuery] = useState(initialQuery)
  const field = useRef<HTMLDivElement>(null)
  const filter = useMemo(() => pickerFilter(items, category), [items, category])
  const checked = [value(items)]
    .flat()
    .filter((entry): entry is T => entry !== null)
  const has = (list: T[], entry: T) =>
    list.some((other) => sameEntry(other, entry))
  const count = keepOpen ? checked.filter(keepOpen).length : 0
  return (
    <Combobox<T, true>
      multiple
      items={items}
      value={checked}
      isItemEqualToValue={sameEntry}
      inputValue={query}
      onInputValueChange={setQuery}
      filter={filter}
      autoHighlight
      onValueChange={(next) => {
        const toggled =
          next.find((entry) => !has(checked, entry)) ??
          checked.find((entry) => !has(next, entry))
        if (toggled) onPick(toggled)
        if (!toggled || !keepOpen?.(toggled)) close()
      }}
      inline
      open
    >
      <div className="flex min-h-0 flex-1 flex-col">
        <div ref={field} className="relative shrink-0 p-2">
          <ComboboxInput
            className="h-10 [&>input]:pr-9! max-sm:[&>input]:text-base"
            showTrigger={false}
            placeholder={searchPlaceholder}
            aria-label={`Search ${label.toLowerCase()}`}
            autoComplete="off"
            autoCorrect="off"
            autoCapitalize="none"
            spellCheck={false}
          >
            <InputGroupAddon>
              <MagnifyingGlassIcon aria-hidden />
            </InputGroupAddon>
          </ComboboxInput>
          {query ? (
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              className="absolute top-3 right-3"
              aria-label="Clear filter"
              onClick={() => {
                setQuery('')
                field.current?.querySelector('input')?.focus()
              }}
            >
              <XIcon aria-hidden />
            </Button>
          ) : null}
        </div>
        <ComboboxEmpty className="flex px-5 py-6 empty:hidden">
          {emptyText}
        </ComboboxEmpty>
        <ComboboxList className="min-h-0 max-h-none flex-1 scroll-pt-8 px-1.5 pb-1.5">
          {(group: PickerGroup<T>) => (
            <ComboboxGroup key={group.value} items={group.items}>
              {group.value ? (
                <ComboboxLabel className="bg-popover sticky top-0 z-10 border-b py-1.5 text-xs font-semibold">
                  {group.value}
                </ComboboxLabel>
              ) : null}
              <ComboboxCollection>
                {(entry: T) => (
                  <ComboboxItem
                    key={entry.value}
                    value={entry}
                    className="min-h-10 cursor-pointer py-1 data-selected:font-semibold max-sm:min-h-12"
                  >
                    {icon?.(entry)}
                    {entry.label}
                  </ComboboxItem>
                )}
              </ComboboxCollection>
            </ComboboxGroup>
          )}
        </ComboboxList>
        {keepOpen ? (
          <div className="flex shrink-0 items-center justify-between gap-2 border-t bg-card p-2 pl-3">
            <span className="text-muted-foreground text-sm" role="status">
              {count ? `${count} selected` : 'Select one or more'}
            </span>
            <Button type="button" onClick={close} className="max-sm:h-11">
              Done
            </Button>
          </div>
        ) : null}
      </div>
    </Combobox>
  )
}

/**
 * Present one family's choices on demand. Short and narrow screens get the
 * whole viewport, so the keyboard doesn't leave a tiny slice of the list.
 */
export function GroupedPicker<T extends PickerEntry>(
  props: GroupedPickerProps<T>
) {
  const { label, face, groups } = props
  const fullScreen = useMediaQuery('(max-width: 639px), (max-height: 459px)')
  const [picker, setPicker] = useState<OpenPicker<T> | null>(null)
  const open = picker !== null
  const setOpen = (next: boolean, initialQuery = '') =>
    setPicker(next ? { items: groups(), initialQuery } : null)
  const valueId = useId()
  const trigger = (
    <button
      type="button"
      role="combobox"
      aria-expanded={open}
      aria-label={label}
      aria-describedby={valueId}
      onKeyDown={(event) => {
        if (
          event.ctrlKey ||
          event.metaKey ||
          event.altKey ||
          event.nativeEvent.isComposing
        )
          return
        const { key } = event
        const arrow = key === 'ArrowDown' || key === 'ArrowUp'
        if (!arrow && (key.length !== 1 || key === ' ')) return
        event.preventDefault()
        setOpen(true, arrow ? '' : key)
      }}
      className="picker-field border-input hover:border-primary focus-visible:ring-ring flex min-h-11 w-full min-w-0 cursor-pointer items-center gap-2 rounded-sm border px-2.5 py-1 text-left text-sm outline-none focus-visible:ring-2 aria-expanded:border-primary"
    >
      <span id={valueId} className="flex min-w-0 flex-1 items-center gap-2">
        {face}
      </span>
      <CaretDownIcon
        aria-hidden
        className="text-muted-foreground size-4 shrink-0"
      />
    </button>
  )
  const list = picker ? (
    <PickerList {...props} {...picker} close={() => setOpen(false)} />
  ) : null

  if (fullScreen) {
    return (
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogTrigger asChild>{trigger}</DialogTrigger>
        <DialogContent
          aria-describedby={undefined}
          className="flex h-dvh max-w-none flex-col gap-0 overflow-hidden rounded-none border-0 p-0 pt-[env(safe-area-inset-top)] pb-[env(safe-area-inset-bottom)] sm:max-w-none"
          onOpenAutoFocus={(event) => {
            // Leave the soft keyboard down until the player taps Search.
            if (
              !picker?.initialQuery &&
              window.matchMedia('(pointer: coarse)').matches &&
              event.target instanceof HTMLElement
            ) {
              event.preventDefault()
              event.target.querySelector<HTMLElement>('h2')?.focus()
            }
          }}
        >
          <DialogTitle
            tabIndex={-1}
            className="shrink-0 border-b py-4 pr-14 pl-4 outline-none"
          >
            {label}
          </DialogTitle>
          {list}
        </DialogContent>
      </Dialog>
    )
  }

  return (
    <Popover modal open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent
        align="start"
        aria-label={label}
        collisionPadding={10}
        className="max-h-[min(26rem,var(--radix-popover-content-available-height))] w-[min(max(19rem,var(--radix-popover-trigger-width)),var(--radix-popover-content-available-width))] gap-0 overflow-hidden p-0"
      >
        {list}
      </PopoverContent>
    </Popover>
  )
}

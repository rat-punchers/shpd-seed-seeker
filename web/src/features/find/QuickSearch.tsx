import { MagnifyingGlassIcon, PlusIcon, XIcon } from '@phosphor-icons/react'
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
import { InputGroupAddon } from '@seed-seeker/design/ui/input-group'
import { Kbd } from '@seed-seeker/design/ui/kbd'
import { useStore } from '@tanstack/react-store'
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { $findView } from '../../app/store/find-view'
import { $query } from '../../app/store/query'
import { hasOpenOverlay } from '../../shared/keyboard'
import { requirementArt } from '../../shared/sprites/requirement-art'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import { typingOrModal } from '../analyze/navigation'
import { useSearchRunning } from '../search/use-search-running'
import { quickAdd, simpleAddProblem } from './quick-add'
import { toSimple } from './simple'
import {
  type ItemChoice,
  type ItemChoiceGroup,
  itemChoiceGroups,
  matchesItem,
} from './simple-items'

/** Flip a long list above the field near the end of a search. On phones
 * the keyboard can shrink the visual viewport without resizing the page. */
function useSuggestionMenu(visible: boolean) {
  const menu = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const list = menu.current
    const field = list?.parentElement
    if (!visible || !list || !field) return
    const viewport = window.visualViewport
    function place() {
      if (!field || !list) return
      const box = field.getBoundingClientRect()
      const top = viewport?.offsetTop ?? 0
      const keyboard = top + (viewport?.height ?? window.innerHeight)
      const actions =
        Number.parseFloat(
          document.documentElement.style.getPropertyValue(
            '--find-actions-height'
          )
        ) || 0
      const above = box.top - top
      const below =
        Math.min(keyboard, window.innerHeight - actions) - box.bottom
      // Prefer opening down when there's room for a heading and four rows.
      const flip = below < 220 && above > below
      list.dataset.side = flip ? 'top' : 'bottom'
      list.style.setProperty(
        '--menu-room',
        `${Math.max(88, (flip ? above : below) - 12)}px`
      )
    }

    place()
    window.addEventListener('scroll', place, { passive: true })
    window.addEventListener('resize', place)
    viewport?.addEventListener('resize', place)
    viewport?.addEventListener('scroll', place)
    return () => {
      window.removeEventListener('scroll', place)
      window.removeEventListener('resize', place)
      viewport?.removeEventListener('resize', place)
      viewport?.removeEventListener('scroll', place)
    }
  }, [visible])
  return menu
}

/** Cross-category search for adding an item without opening the full sheet. */
export function QuickSearch() {
  const root = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const [query, setQuery] = useState('')
  const [open, setOpen] = useState(false)
  const [message, setMessage] = useState('')
  const [error, setError] = useState<string | null>(null)
  const running = useSearchRunning()
  const simple = useStore($findView) === 'simple'
  const blocked = useStore($query, (query) =>
    simple ? simpleAddProblem(toSimple(query)) : null
  )
  const visible = open && !running && !blocked
  const menu = useSuggestionMenu(visible)
  const groups = useMemo(() => itemChoiceGroups(), [])

  useEffect(() => {
    function focus(event: KeyboardEvent) {
      if (
        event.key !== '/' ||
        event.defaultPrevented ||
        event.repeat ||
        event.metaKey ||
        event.ctrlKey ||
        event.altKey ||
        typingOrModal(event) ||
        hasOpenOverlay() ||
        blocked ||
        running
      )
        return
      event.preventDefault()
      input.current?.focus()
      input.current?.select()
      setOpen(true)
    }
    window.addEventListener('keydown', focus)
    return () => window.removeEventListener('keydown', focus)
  }, [running, blocked])

  // Keep the suggestions in the form. The rest of the page stays accessible
  // while the input has focus, and Tab can move straight on to the editor.
  useEffect(() => {
    if (!visible) return
    function outside(event: Event) {
      if (!root.current?.contains(event.target as Node)) setOpen(false)
    }
    document.addEventListener('focusin', outside)
    document.addEventListener('pointerdown', outside)
    return () => {
      document.removeEventListener('focusin', outside)
      document.removeEventListener('pointerdown', outside)
    }
  }, [visible])

  if (blocked) return <p className="text-sm text-muted-foreground">{blocked}</p>

  function add(choice: ItemChoice) {
    const problem = quickAdd(choice)
    setOpen(false)
    setError(problem)
    if (problem) return
    setQuery('')
    setMessage(`Added ${choice.label} to your search.`)
    if (simple) {
      const index = $query.get().requirements.length - 1
      requestAnimationFrame(() => {
        const row = document.querySelector<HTMLElement>(
          `[data-item-index="${index}"]`
        )
        row?.focus({ preventScroll: true })
        row?.scrollIntoView({ block: 'nearest' })
      })
    }
  }

  return (
    <div className="relative min-w-0 flex-1" ref={root}>
      <Combobox<ItemChoice>
        inline
        autoHighlight
        items={groups}
        filter={matchesItem}
        value={null}
        open={visible}
        disabled={running}
        inputValue={query}
        onInputValueChange={(text, details) => {
          if (details.reason === 'item-press') return
          setOpen(true)
          setError(null)
          setQuery(text)
          setMessage('')
        }}
        onValueChange={(choice) => {
          if (choice) add(choice)
        }}
      >
        <ComboboxInput
          ref={input}
          id="quick-search"
          onFocus={() => setOpen(true)}
          onClick={() => setOpen(true)}
          onKeyDown={(event) => {
            // Keep Enter inside the picker even with no highlighted option.
            if (event.key === 'Enter' && !event.nativeEvent.isComposing)
              event.preventDefault()
            if (event.key === 'Escape' && visible) {
              event.preventDefault()
              setOpen(false)
            } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
              setOpen(true)
            }
          }}
          aria-label="Search all items"
          aria-expanded={visible}
          {...(!visible && { 'aria-activedescendant': undefined })}
          aria-keyshortcuts="/"
          autoComplete="off"
          autoCorrect="off"
          spellCheck={false}
          autoCapitalize="none"
          showTrigger={false}
          placeholder="Search all items…"
          className="item-search h-12 w-full gap-1 rounded-lg [&_input]:text-base"
        >
          <InputGroupAddon>
            <MagnifyingGlassIcon aria-hidden className="size-5" />
          </InputGroupAddon>
          {query ? (
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              aria-label="Clear item search"
              onClick={() => {
                setQuery('')
                setOpen(true)
                input.current?.focus()
              }}
            >
              <XIcon />
            </Button>
          ) : (
            <Kbd aria-hidden className="hidden lg:inline-flex">
              /
            </Kbd>
          )}
        </ComboboxInput>
        {visible ? (
          <div
            ref={menu}
            className="absolute inset-x-0 z-40 overflow-hidden rounded-lg border bg-popover text-popover-foreground shadow-window data-[side=top]:bottom-full data-[side=top]:mb-1 data-[side=bottom]:top-full data-[side=bottom]:mt-1"
          >
            <ComboboxEmpty className="flex px-4 py-5 text-sm empty:p-0">
              No items found. Try a shorter name or a category like “wand”.
            </ComboboxEmpty>
            <ComboboxList className="max-h-[min(21rem,45dvh,var(--menu-room))] scroll-pt-8 p-1">
              {(group: ItemChoiceGroup) => (
                <ComboboxGroup key={group.value} items={group.items}>
                  <ComboboxLabel className="bg-popover sticky top-0 z-10 border-b text-xs font-semibold">
                    {group.value}
                  </ComboboxLabel>
                  <ComboboxCollection>
                    {(choice: ItemChoice) => (
                      <ComboboxItem
                        key={choice.value}
                        value={choice}
                        className="min-h-11 cursor-pointer gap-3 py-1 pr-3"
                      >
                        <ItemSprite art={requirementArt(choice)} />
                        {choice.label}
                        <PlusIcon
                          className="text-primary ml-auto"
                          aria-hidden
                        />
                      </ComboboxItem>
                    )}
                  </ComboboxCollection>
                </ComboboxGroup>
              )}
            </ComboboxList>
          </div>
        ) : null}
      </Combobox>
      {error ? (
        <p role="alert" className="text-sm text-destructive mt-1">
          {error}
        </p>
      ) : null}
      <span role="status" className="sr-only">
        {message}
      </span>
    </div>
  )
}

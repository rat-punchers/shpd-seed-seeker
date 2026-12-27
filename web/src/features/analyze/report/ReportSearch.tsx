import { MagnifyingGlassIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@seed-seeker/design/ui/dialog'
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
} from '@seed-seeker/design/ui/input-group'
import { Kbd } from '@seed-seeker/design/ui/kbd'
import {
  type KeyboardEvent as ReactKeyEvent,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from 'react'
import type { SeedReport } from '../../../engine/types/report'
import { hideItemDetail } from './item-detail-store'
import { ReportSearchResult } from './ReportSearchResult'
import { type ReportHit, reportHits, reportIndex } from './report-search'
import { hasSection } from './report-text'

export function ReportSearch({
  report,
  onJump,
}: {
  report: SeedReport
  onJump: (hit: ReportHit) => void
}) {
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [cursor, setCursor] = useState(0)
  const input = useRef<HTMLInputElement>(null)
  const choice = useRef<ReportHit | null>(null)
  const listId = useId()
  const list = useRef<HTMLDivElement>(null)
  const index = useMemo(() => (open ? reportIndex(report) : []), [report, open])
  const results = useMemo(() => reportHits(index, query), [index, query])
  const active = Math.min(cursor, results.length - 1)
  const selectedId = active >= 0 ? `${listId}-${active}` : undefined
  const gems = hasSection(report, 'ringGems') ? report.ringGems : undefined

  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if (
        event.key !== '/' ||
        event.metaKey ||
        event.ctrlKey ||
        event.altKey ||
        event.defaultPrevented ||
        event.repeat ||
        event.isComposing ||
        (event.target instanceof HTMLElement &&
          (event.target.isContentEditable ||
            event.target.closest(
              'input, textarea, select, [role="combobox"]'
            ))) ||
        document.querySelector(
          'dialog[open], [role="dialog"]:not([data-slot="item-detail"])'
        )
      )
        return
      event.preventDefault()
      hideItemDetail()
      setOpen(true)
    }
    window.addEventListener('keydown', shortcut)
    return () => window.removeEventListener('keydown', shortcut)
  }, [])

  function select(position: number) {
    const hit = results[position]
    if (!hit) return
    choice.current = hit
    setCursor(position)
    setOpen(false)
  }

  function changeQuery(text: string) {
    setQuery(text)
    setCursor(0)
    if (list.current) list.current.scrollTop = 0
  }

  function navigate(event: ReactKeyEvent<HTMLInputElement>) {
    if (event.nativeEvent.isComposing || !results.length) return
    if (event.key === 'Enter') {
      event.preventDefault()
      select(active)
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      const delta = event.key === 'ArrowDown' ? 1 : -1
      const next = (active + delta + results.length) % results.length
      setCursor(next)
      document
        .getElementById(`${listId}-${next}`)
        ?.scrollIntoView({ block: 'nearest' })
    }
  }

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button
          type="button"
          variant="outline"
          size="icon-lg"
          className="gap-2 xl:w-auto xl:px-3"
          aria-label="Search report"
          aria-keyshortcuts="/"
          title="Search report (/)"
        >
          <MagnifyingGlassIcon className="size-5" />
          <span className="hidden xl:inline">Search</span>
          <Kbd className="hidden xl:inline-flex">/</Kbd>
        </Button>
      </DialogTrigger>
      <DialogContent
        className="grid h-[min(32rem,calc(100dvh-2rem))] grid-rows-[auto_auto_auto_minmax(0,1fr)] gap-3 p-4 sm:max-w-lg"
        onOpenAutoFocus={(event) => {
          event.preventDefault()
          hideItemDetail()
          input.current?.focus()
          input.current?.select()
          if (selectedId)
            document
              .getElementById(selectedId)
              ?.scrollIntoView({ block: 'nearest' })
        }}
        onCloseAutoFocus={(event) => {
          const hit = choice.current
          if (!hit) return
          event.preventDefault()
          choice.current = null
          onJump(hit)
        }}
      >
        <DialogHeader>
          <DialogTitle>Search report</DialogTitle>
          <DialogDescription>
            Jump to an item, quest or floor in {report.seed.code}.
          </DialogDescription>
        </DialogHeader>
        <InputGroup className="h-11">
          <InputGroupAddon>
            <MagnifyingGlassIcon />
          </InputGroupAddon>
          <InputGroupInput
            ref={input}
            role="combobox"
            aria-label="Search this seed"
            aria-controls={listId}
            aria-expanded="true"
            aria-autocomplete="list"
            aria-activedescendant={selectedId}
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            className="text-base"
            placeholder="Name, color, rune, floor…"
            value={query}
            onChange={(event) => changeQuery(event.target.value)}
            onKeyDown={navigate}
          />
          {query ? (
            <InputGroupAddon align="inline-end">
              <InputGroupButton
                aria-label="Clear report search"
                size="icon-sm"
                onClick={() => {
                  changeQuery('')
                  input.current?.focus()
                }}
              >
                <XIcon />
              </InputGroupButton>
            </InputGroupAddon>
          ) : null}
        </InputGroup>
        <div className="text-muted-foreground flex justify-between gap-2 text-sm">
          <span role="status">
            {query.trim()
              ? results.length === 0
                ? 'No matches in this report'
                : `${results.length} ${results.length === 1 ? 'match' : 'matches'}`
              : 'Jump to a highlight'}
          </span>
          <span className="hidden sm:inline">
            <Kbd>↑</Kbd> <Kbd>↓</Kbd> move <Kbd>Enter</Kbd> jump
          </span>
        </div>
        <div
          className="min-h-0 overflow-y-auto overscroll-contain border-t"
          ref={list}
        >
          {results.length === 0 ? (
            <p className="text-muted-foreground px-4 py-8 text-center">
              Try a shorter name, a potion color or a floor number.
            </p>
          ) : null}
          <div
            id={listId}
            role="listbox"
            aria-label="Report matches"
            className="divide-y"
          >
            {results.map((hit, i) => (
              <button
                type="button"
                role="option"
                key={i}
                id={`${listId}-${i}`}
                tabIndex={-1}
                aria-selected={i === active}
                className="hover:bg-muted aria-selected:bg-accent flex w-full cursor-pointer items-center gap-2 px-2 py-2 text-left"
                onClick={() => select(i)}
              >
                <ReportSearchResult hit={hit} gems={gems} />
              </button>
            ))}
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}

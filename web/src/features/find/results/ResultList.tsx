import { CaretLeftIcon, CaretRightIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  NativeSelect,
  NativeSelectOption,
} from '@seed-seeker/design/ui/native-select'
import { useStore } from '@tanstack/react-store'
import { useRef } from 'react'
import { searchStore } from '../../search/store'
import { resultsTabsStore } from '../../search/tabs'
import {
  $previewPicks,
  listedMatches,
  pickPreview,
  previewedMatch,
} from '../preview/selection'
import { ResultRow } from '../ResultRow'

// A 1,024-match run can update many times per second. Mount only the rows
// being browsed. The selected code, not a separate page counter, determines
// the page so J/K and the preview's arrows can cross page boundaries.
const PAGE_SIZE = 32

function PagePicker({
  start,
  count,
  onJump,
}: {
  start: number
  count: number
  onJump: (index: number) => void
}) {
  const header = useRef<HTMLElement>(null)

  function jump(index: number) {
    onJump(index)
    // When the pager is stuck, reveal the start of the new page as well.
    const section = header.current?.parentElement
    if (section && section.getBoundingClientRect().top < 0)
      section.scrollIntoView?.({ block: 'start' })
  }

  return (
    <nav
      ref={header}
      aria-label="Matching seed pages"
      className="bg-background sticky z-10 flex h-12 items-center gap-1.5"
    >
      <Button
        type="button"
        variant="ghost"
        size="icon"
        aria-label="Previous page of seeds"
        disabled={start === 0}
        onClick={() => jump(start - PAGE_SIZE)}
      >
        <CaretLeftIcon />
      </Button>
      <NativeSelect
        aria-label="Seed range"
        className="min-w-0 flex-1 text-center tabular-nums"
        value={start}
        onChange={(event) => jump(Number(event.currentTarget.value))}
      >
        {Array.from({ length: Math.ceil(count / PAGE_SIZE) }, (_, page) => {
          const offset = page * PAGE_SIZE
          return (
            <NativeSelectOption key={offset} value={offset}>
              {offset + 1}–{Math.min(offset + PAGE_SIZE, count)} of{' '}
              {count.toLocaleString()}
            </NativeSelectOption>
          )
        })}
      </NativeSelect>
      <Button
        type="button"
        variant="ghost"
        size="icon"
        aria-label="Next page of seeds"
        disabled={start + PAGE_SIZE >= count}
        onClick={() => jump(start + PAGE_SIZE)}
      >
        <CaretRightIcon />
      </Button>
    </nav>
  )
}

export function ResultList({ preview }: { preview: boolean }) {
  const matches = useStore(searchStore, (search) => search.matches)
  const tab = useStore(resultsTabsStore, (state) => state.activeId)
  const pick = useStore($previewPicks, (picks) => picks[tab])
  const shown = listedMatches(matches)
  const selected = previewedMatch(shown, pick)
  const index = selected ? shown.indexOf(selected) : 0
  const start = Math.floor(index / PAGE_SIZE) * PAGE_SIZE
  const paged = shown.length > PAGE_SIZE

  return (
    <section aria-labelledby="find-results-heading" className="matches">
      <h2
        id="find-results-heading"
        className="flex items-center gap-2 pb-3 font-pixel text-px-1"
      >
        Matching seeds{' '}
        <span className="match-count font-sans text-xs font-semibold tabular-nums">
          {shown.length.toLocaleString()}
        </span>
      </h2>
      {preview ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="sr-only focus-visible:not-sr-only"
          onClick={() => {
            const panel = document.getElementById('seed-preview')
            panel?.focus({ preventScroll: true })
          }}
        >
          Skip to seed preview
        </Button>
      ) : null}
      {paged ? (
        <PagePicker
          start={start}
          count={shown.length}
          onJump={(offset) => {
            const next = shown[offset]
            if (next) pickPreview(next.code)
          }}
        />
      ) : null}
      <ol
        start={start + 1}
        className={`seed-list ${paged ? '[--pager-height:3rem]' : ''}`}
      >
        {shown.slice(start, start + PAGE_SIZE).map((match, offset) => (
          <li key={match.code}>
            <ResultRow
              match={match}
              index={start + offset}
              preview={preview}
              selected={match === selected && (preview || pick === match.code)}
              onPreview={pickPreview}
            />
          </li>
        ))}
      </ol>
    </section>
  )
}

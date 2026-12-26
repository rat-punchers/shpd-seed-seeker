import { ArrowRightIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { cn } from '@seed-seeker/design/utils'
import { memo, useEffect, useRef } from 'react'
import type { ParsedSeed } from '../../engine/types'
import { getItem } from '../../shared/game/catalog'
import { itemArt } from '../../shared/sprites/sprites'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import { CopySeedButton } from './preview/CopySeedButton'
import { analyzeMatch } from './run'

/** A chosen trinket matters for reproducing a match, even on a phone. */
function TrinketMark({ match }: { match: ParsedSeed }) {
  const trinket = match.selectedTrinket
    ? getItem(match.selectedTrinket)
    : undefined
  if (trinket)
    return (
      <span
        className="text-muted-foreground flex min-w-0 items-center gap-1 text-xs"
        title={trinket.name}
      >
        <ItemSprite art={itemArt(trinket.sprite)} size={16} />
        <span className="truncate">{trinket.name}</span>
      </span>
    )
  if (match.selectedTrinket !== null) return null
  return <span className="sr-only">No trinket</span>
}

/** The seed button covers the row except for the copy and Analyze actions. */
export const ResultRow = memo(function ResultRow({
  match,
  index,
  selected,
  preview,
  onPreview,
}: {
  match: ParsedSeed
  index: number
  selected: boolean
  preview: boolean
  onPreview: (code: string) => void
}) {
  const rowRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (selected) rowRef.current?.scrollIntoView?.({ block: 'nearest' })
  }, [selected])

  function open() {
    onPreview(match.code)
    analyzeMatch(match)
  }

  const analyzeLabel = `Analyze seed ${match.code}`
  return (
    <div
      ref={rowRef}
      data-testid="result-row"
      data-selected={selected || undefined}
      className={cn(
        'group/result relative flex min-h-11 items-center gap-1 border-l-[3px] px-1 py-1.5',
        selected
          ? 'border-primary bg-accent'
          : 'hover:bg-muted border-transparent'
      )}
      style={{
        scrollMarginTop:
          'calc(var(--results-tabs-height, 3rem) + var(--pager-height, 0rem) + 0.25rem)',
      }}
    >
      <span
        aria-hidden="true"
        className="text-muted-foreground mr-1 w-7 shrink-0 text-right text-xs tabular-nums"
      >
        {index + 1}
      </span>
      <div className="min-w-0 flex-1">
        <h3 className="font-mono text-sm font-semibold">
          <button
            type="button"
            id={selected ? 'selected-result' : undefined}
            className="focus-visible:before:ring-ring cursor-pointer scroll-mt-[calc(var(--results-tabs-height,3rem)+var(--pager-height,0rem)+1rem)] outline-none before:absolute before:inset-0 focus-visible:before:ring-2 focus-visible:before:ring-inset"
            aria-label={preview ? `Preview ${match.code}` : analyzeLabel}
            aria-current={selected ? 'true' : undefined}
            onClick={() => (preview ? onPreview(match.code) : open())}
            onDoubleClick={preview ? open : undefined}
          >
            <span className="relative select-all">{match.code}</span>
          </button>
        </h3>
        <TrinketMark match={match} />
      </div>
      <CopySeedButton
        code={match.code}
        className="text-muted-foreground relative pointer-coarse:size-10"
      />
      {preview ? (
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          className="text-muted-foreground group-data-selected/result:text-primary relative pointer-coarse:size-10"
          aria-label={analyzeLabel}
          title="Analyze seed"
          onClick={open}
        >
          <ArrowRightIcon />
        </Button>
      ) : (
        <ArrowRightIcon
          aria-hidden="true"
          className="text-muted-foreground pointer-events-none mx-2 size-4"
        />
      )}
    </div>
  )
})

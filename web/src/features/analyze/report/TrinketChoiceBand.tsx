import { PixelCheck } from '@seed-seeker/design/spd/pixel-icons'
import {
  ToggleGroup,
  ToggleGroupItem,
} from '@seed-seeker/design/ui/toggle-group'
import { useRef } from 'react'
import type {
  ReportItemRef,
  ReportTrinkets,
} from '../../../engine/types/report'
import { itemArt } from '../../../shared/sprites/sprites'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import {
  type DetailSubject,
  scheduleHideItemDetail,
  showItemDetail,
  togglePinItemDetail,
} from './item-detail-store'
import {
  type TrinketChoice,
  trinketEffect,
  trinketEffectLabel,
} from './trinket'

function selectedNote(trinkets: ReportTrinkets): string {
  const from = trinkets.timing?.firstEffectiveDepth
  const floors = from ? `Floors ${from}+` : 'Later floors'
  const selected = trinkets.offers.find(
    (offer) => offer.id === trinkets.selected
  )
  if (!selected) return `${floors} are generated with no trinket.`
  switch (trinketEffect(trinkets, selected.id)) {
    case 'unmodeled':
      return `${selected.name} changes generated floors, but the engine does not model that yet. ${floors} may differ from the game.`
    case 'none':
      return `${selected.name} only changes play, not generated floors.`
    default:
      return `${floors} are generated with ${selected.name}.`
  }
}

/** A transmutation result: hover shows the game's text, a click pins it. */
function TransmutationSlot({
  trinket,
  step,
}: {
  trinket: ReportItemRef
  step: number
}) {
  const ref = useRef<HTMLButtonElement>(null)
  const subject: DetailSubject = {
    kind: 'trinket',
    trinket,
    note: `Transmutation result ${step}.`,
  }
  return (
    <button
      ref={ref}
      type="button"
      data-slot="trinket-box"
      aria-label={`${step}. ${trinket.name}${trinket.matched ? ', used by the query' : ''}`}
      className="grid size-11 shrink-0 cursor-pointer place-items-center rounded-lg p-0 hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring"
      onPointerMove={(event) => {
        if (event.pointerType !== 'touch')
          showItemDetail(event.currentTarget, subject)
      }}
      onPointerLeave={() => ref.current && scheduleHideItemDetail(ref.current)}
      onClick={() => ref.current && togglePinItemDetail(ref.current, subject)}
    >
      <ItemSprite art={itemArt(trinket.spriteIndex)} size={32} />
    </button>
  )
}

/**
 * The Catalyst's four offers as one choice; picking one regenerates the
 * report with it, pressing it again switches to No Trinket.
 */
export function TrinketChoiceBand({
  trinkets,
  choice,
}: {
  trinkets: ReportTrinkets
  choice: TrinketChoice
}) {
  const value = trinkets.selected ?? ''
  return (
    <section
      data-trinket-choice
      aria-labelledby="trinket-choice-title"
      className="flex flex-col gap-2 py-1"
      aria-busy={choice.busy}
    >
      <div className="space-y-1">
        <h4 id="trinket-choice-title" className="text-sm font-semibold">
          Trinket Catalyst
        </h4>
        <p className="text-muted-foreground text-sm">
          The Catalyst offers these trinkets. Select the one you take to apply
          it, or press it again for no trinket.
        </p>
      </div>

      <ToggleGroup
        type="single"
        spacing={2}
        className="grid w-full grid-cols-2 items-stretch sm:grid-cols-4"
        value={value}
        disabled={choice.busy}
        aria-label="Trinket to take from the Catalyst"
        onValueChange={(next) => {
          if (next === value) return
          choice.select(next === '' ? 'none' : next)
        }}
      >
        {trinkets.offers.map((offer) => {
          const effect = trinketEffect(trinkets, offer.id)
          return (
            <ToggleGroupItem
              key={offer.id}
              value={offer.id}
              aria-label={
                offer.matched ? `${offer.name}, matches the query` : offer.name
              }
              data-matched={offer.matched || undefined}
              className="h-auto min-w-0 cursor-pointer flex-col justify-start gap-1 px-2 py-2 whitespace-normal data-[state=on]:bg-accent"
              onPointerMove={(event) => {
                if (event.pointerType === 'touch') return
                showItemDetail(event.currentTarget, {
                  kind: 'trinket',
                  trinket: offer,
                  note: effect
                    ? `Offered by the Trinket Catalyst. ${trinketEffectLabel(effect)}.`
                    : 'Offered by the Trinket Catalyst.',
                })
              }}
              onPointerLeave={(event) =>
                scheduleHideItemDetail(event.currentTarget)
              }
            >
              <span className="relative grid">
                <ItemSprite art={itemArt(offer.spriteIndex)} size={32} />
                {offer.matched ? (
                  <PixelCheck className="slot-match absolute -bottom-1 -left-2 size-4" />
                ) : null}
              </span>
              <span className="text-foreground text-center leading-tight">
                {offer.name}
              </span>
              {effect ? (
                <span className="text-muted-foreground text-center text-xs leading-tight font-normal">
                  {trinketEffectLabel(effect)}
                </span>
              ) : null}
            </ToggleGroupItem>
          )
        })}
      </ToggleGroup>

      <p className="text-muted-foreground text-sm" aria-live="polite">
        {choice.busy ? 'Regenerating floors…' : selectedNote(trinkets)}
      </p>

      {trinkets.transmutationOrder.length > 0 ? (
        <div data-transmutation-order className="flex flex-col gap-1">
          <p className="text-muted-foreground text-xs">Transmutation order</p>
          <ol className="flex flex-wrap gap-1">
            {trinkets.transmutationOrder.map((item, index) => (
              <li key={`${index}-${item.id}`}>
                <TransmutationSlot trinket={item} step={index + 1} />
              </li>
            ))}
          </ol>
        </div>
      ) : null}
    </section>
  )
}

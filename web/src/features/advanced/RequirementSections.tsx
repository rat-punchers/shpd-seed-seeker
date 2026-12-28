import { CaretRightIcon, FunnelSimpleIcon } from '@phosphor-icons/react'
import { Badge } from '@seed-seeker/design/ui/badge'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@seed-seeker/design/ui/collapsible'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useEffect, useRef } from 'react'
import { $query } from '../../app/store/query'
import type { BoardResponse } from '../../engine/types'
import { RequirementBoard } from './board/RequirementBoard'
import { AdvancedSettings } from './settings/AdvancedSettings'
import { HelpNote } from './settings/parts'
import { $savedFocus, applyBoardEdits, openEditor, removeResin } from './store'

function BlanketTrigger({ count }: { count: number }) {
  return (
    <div className="hover:bg-muted/60 -mx-1.5 flex min-h-10 laptop:min-h-9 items-center gap-1 rounded-sm px-1.5 transition-colors pointer-coarse:min-h-11">
      <CollapsibleTrigger className="focus-visible:ring-ring flex min-h-10 laptop:min-h-9 flex-1 cursor-pointer items-center gap-2 rounded-sm text-left text-sm font-semibold outline-none focus-visible:ring-2 pointer-coarse:min-h-11">
        <span className="grid size-5 place-items-center" aria-hidden>
          <FunnelSimpleIcon className="text-muted-foreground size-4" />
        </span>
        <span>Blanket Requirements</span>
        {count > 0 ? (
          <Badge
            variant="secondary"
            className="bg-accent text-accent-foreground h-5 min-w-5 px-1 tabular-nums"
          >
            {count}
          </Badge>
        ) : null}
        <CaretRightIcon
          aria-hidden
          className="text-muted-foreground ml-auto size-3.5 shrink-0 transition-transform group-data-[state=open]/blanket:rotate-90"
        />
      </CollapsibleTrigger>
      <HelpNote label="About blanket requirements">
        Looking for three wands, with one at +3 from the Wandmaker? Add all
        three above. Then add a blanket for Any wand at +3 with Wandmaker reward
        as its source. One of your three wands must meet both filters.
      </HelpNote>
    </div>
  )
}

/** Focus a saved chip after the dialog closes, but never on a later visit. */
function useSavedFocus() {
  const saved = useStore($savedFocus)
  const previous = useRef(saved)
  useEffect(() => {
    if (!saved || saved === previous.current) return
    previous.current = saved
    const frame = requestAnimationFrame(() => {
      const chip = document.querySelector<HTMLElement>(
        `[data-chip="${saved.key}"] [data-slot="chip"]`
      )
      chip?.focus({ preventScroll: true })
      chip?.scrollIntoView?.({ block: 'nearest' })
    })
    return () => cancelAnimationFrame(frame)
  }, [saved])
}

/** Ordinary items and filters on the items that satisfy those requirements. */
export function RequirementSections({
  board,
  search,
  categories,
}: {
  board: BoardResponse
  search?: ReactNode
  categories?: ReactNode
}) {
  const query = useStore($query)
  const { items, counts, resin: resinChip } = board
  useSavedFocus()

  const boardFor = (blanket: boolean) => (
    <RequirementBoard
      blanket={blanket}
      search={blanket ? undefined : search}
      items={items.filter((item) => item.blanket === blanket)}
      {...(!blanket && query.arcaneResin && resinChip
        ? {
            resin: {
              chip: resinChip,
              onEdit: () => void openEditor({ type: 'resin' }),
              onRemove: removeResin,
            },
          }
        : {})}
      onEdits={applyBoardEdits}
      onEdit={(key) => openEditor({ type: 'row', key })}
      onAdd={() => void openEditor({ type: 'new', blanket })}
    />
  )

  return (
    <div className="flex min-w-0 flex-col gap-3 sm:gap-4 short-phone:gap-2">
      <section aria-label="Requirements" className="space-y-3">
        {boardFor(false)}
        {counts.ordinary === 0 && !query.arcaneResin ? categories : null}
      </section>
      <AdvancedSettings blankets={counts.blanket}>
        <section aria-label="Blanket Requirements">
          <Collapsible className="group/blanket flex flex-col">
            <BlanketTrigger count={counts.blanket} />
            <CollapsibleContent
              forceMount
              className="data-[state=closed]:hidden"
            >
              <div className="flex flex-col gap-2 pt-1 pb-2">
                <p className="text-muted-foreground text-sm">
                  {counts.ordinary === 0
                    ? 'Add an item above first. A blanket puts extra conditions on an item you already need.'
                    : 'Each blanket must match at least one required item or a wand that supplies Arcane Resin. The same item can satisfy several blankets.'}
                </p>
                {boardFor(true)}
              </div>
            </CollapsibleContent>
          </Collapsible>
        </section>
      </AdvancedSettings>
    </div>
  )
}

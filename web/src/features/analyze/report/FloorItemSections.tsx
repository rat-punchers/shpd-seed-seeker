import { InfoIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Popover,
  PopoverContent,
  PopoverDescription,
  PopoverHeader,
  PopoverTitle,
  PopoverTrigger,
} from '@seed-seeker/design/ui/popover'
import type {
  ReportFloor,
  ReportItem,
  SeedReport,
} from '../../../engine/types/report'
import type { RingGems } from '../../../shared/sprites/sprites'
import { floorItemGroups } from './floor-items'
import { ItemSlot } from './ItemSlot'
import { hasSection } from './report-text'

function VariableItemsPopover() {
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label="About items that vary with gameplay"
        >
          <InfoIcon />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" className="w-80">
        <PopoverHeader>
          <PopoverTitle>Varies with gameplay</PopoverTitle>
          <PopoverDescription>
            A question mark means your choices, trinkets or challenges can
            change which item appears.
          </PopoverDescription>
        </PopoverHeader>
      </PopoverContent>
    </Popover>
  )
}

/** A row of item slots. */
export function ItemList({
  items,
  ringGems,
}: {
  items: ReportItem[]
  ringGems?: RingGems
}) {
  return (
    <ul className="flex min-w-0 flex-wrap gap-x-0.5 gap-y-1 sm:gap-x-2">
      {items.map((item, index) => (
        <li key={`${item.id}-${index}`} className="shrink-0">
          <ItemSlot item={item} ringGems={ringGems} />
        </li>
      ))}
    </ul>
  )
}

export function ItemGroupSection({
  label,
  items,
  empty,
  ringGems,
}: {
  label: string
  items: ReportItem[]
  empty?: string
  ringGems?: RingGems
}) {
  const variable = items.some((item) => item.prediction === 'variable')
  return (
    <section
      aria-label={label}
      className="flex flex-col gap-1 sm:grid sm:grid-cols-[8rem_minmax(0,1fr)] sm:items-start sm:gap-3"
    >
      <div className="flex items-center gap-1 sm:min-h-11">
        <p className="text-sm font-medium">
          {label}
          {items.length > 0 ? (
            <span className="text-muted-foreground ml-2 font-normal tabular-nums">
              {items.length}
            </span>
          ) : null}
        </p>
        {variable ? <VariableItemsPopover /> : null}
      </div>
      {items.length > 0 ? (
        <ItemList items={items} ringGems={ringGems} />
      ) : empty ? (
        <p className="text-muted-foreground text-sm sm:py-3">{empty}</p>
      ) : null}
    </section>
  )
}

/** A floor's notable, other and shop items. */
export function FloorItemSections({
  floor,
  report,
}: {
  floor: ReportFloor
  report: SeedReport
}) {
  const { notable, other, shop } = floorItemGroups(floor, report)
  const ringGems = hasSection(report, 'ringGems') ? report.ringGems : undefined
  return (
    <>
      <ItemGroupSection
        label="Notable"
        items={notable}
        empty="No notable items on this floor."
        ringGems={ringGems}
      />
      {other.length > 0 ? (
        <ItemGroupSection
          label="Other items"
          items={other}
          ringGems={ringGems}
        />
      ) : null}
      {shop.length > 0 ? (
        <ItemGroupSection label="Shop" items={shop} ringGems={ringGems} />
      ) : null}
    </>
  )
}

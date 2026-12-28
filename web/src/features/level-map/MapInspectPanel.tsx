import { XIcon } from '@phosphor-icons/react'
import { PixelPin } from '@seed-seeker/design/spd/pixel-icons'
import { Badge } from '@seed-seeker/design/ui/badge'
import { Button } from '@seed-seeker/design/ui/button'
import { cn } from '@seed-seeker/design/utils'
import type { ReactNode } from 'react'
import { CurseBadge } from '../../shared/ui/CurseBadge'
import {
  inspectionBounds,
  kindName,
  type MapInspection,
} from './item-inspection'
import { MapItemPicture } from './MapItemPicture'
import { MobPortrait } from './MobPortrait'
import { itemTitle, tileAddress } from './map-places'
import { detailsPosition, type MapFrame } from './map-view'
import type {
  MapBundle,
  MapMob,
  MapPlant,
  MapTooltipItem,
  MapTrap,
} from './types'

function PictureRow({
  picture,
  children,
}: {
  picture?: ReactNode
  children: ReactNode
}) {
  if (!picture) return children
  return (
    <div className="flex items-start gap-3">
      <div className="shrink-0">{picture}</div>
      <div className="min-w-0 flex-1">{children}</div>
    </div>
  )
}

function ObjectSection({
  title,
  note,
  desc,
  badges,
}: {
  title: string
  note?: string | null
  desc?: string | null
  badges?: ReactNode
}) {
  return (
    <div className="flex flex-col gap-1">
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <p className="text-popover-foreground font-semibold">{title}</p>
        {badges}
      </div>
      {note ? <p className="text-muted-foreground text-sm">{note}</p> : null}
      {desc ? (
        <p className="text-muted-foreground text-sm whitespace-pre-wrap">
          {desc}
        </p>
      ) : null}
    </div>
  )
}

function ItemSection({ item }: { item: MapTooltipItem }) {
  const curse = item.curse ?? (item.cursed ? 'Cursed' : null)
  return (
    <PictureRow picture={<MapItemPicture item={item} />}>
      <ObjectSection
        title={itemTitle(item)}
        note={item.enchantment ? `Enchanted with ${item.enchantment}.` : null}
        desc={item.description}
        badges={
          <>
            {curse ? <CurseBadge label={curse} /> : null}
            {item.deterministic ? null : (
              <Badge variant="warning">Varies with play</Badge>
            )}
          </>
        }
      />
    </PictureRow>
  )
}

/** The mob as the game's examine window shows it: portrait, name, description. */
function MobSection({ mob, bundle }: { mob: MapMob; bundle: MapBundle }) {
  const detail = bundle.map.mobDetails?.[mob.kind]
  return (
    <PictureRow
      picture={detail ? <MobPortrait bundle={bundle} detail={detail} /> : null}
    >
      <ObjectSection
        title={detail?.name ?? kindName(mob.kind)}
        desc={detail?.description}
        badges={
          mob.approximate ? <Badge variant="warning">May differ</Badge> : null
        }
      />
    </PictureRow>
  )
}

function PlantSection({
  plant,
  bundle,
}: {
  plant: MapPlant
  bundle: MapBundle
}) {
  const detail = bundle.map.plantDetails?.[plant.kind]
  return (
    <PictureRow
      picture={detail ? <MobPortrait bundle={bundle} detail={detail} /> : null}
    >
      <ObjectSection
        title={detail?.name ?? kindName(plant.kind)}
        desc={detail?.description}
      />
    </PictureRow>
  )
}

function TrapSection({ trap }: { trap: MapTrap }) {
  return (
    <ObjectSection
      title={kindName(trap.kind)}
      note={trap.active ? null : 'Inactive.'}
      badges={trap.hidden ? <Badge variant="secondary">Hidden</Badge> : null}
    />
  )
}

/** Description panel for one map tile: everything generated on it. */
export function MapInspectPanel({
  inspection,
  bundle,
  frame,
  onUnpin,
}: {
  inspection: MapInspection
  bundle: MapBundle
  frame: MapFrame
  onUnpin?: () => void
}) {
  const { map } = bundle
  const bounds = inspectionBounds(inspection, map.width, map.scene.tileSize)
  const address = tileAddress(inspection.cell, map.width)
  const { tip, carrier, mobs, traps, plants } = inspection
  const sections: ReactNode[] = [
    ...(carrier
      ? [<MobSection key="carrier" mob={carrier} bundle={bundle} />]
      : []),
    ...(tip?.items ?? []).map((item, index) => (
      <ItemSection key={`item-${index}`} item={item} />
    )),
    ...mobs.map((mob, index) => (
      <MobSection key={`mob-${index}`} mob={mob} bundle={bundle} />
    )),
    ...traps.map((trap, index) => (
      <TrapSection key={`trap-${index}`} trap={trap} />
    )),
    ...plants.map((plant, index) => (
      <PlantSection key={`plant-${index}`} plant={plant} bundle={bundle} />
    )),
  ]
  return (
    <div
      data-slot="map-inspect"
      data-pinned={onUnpin ? true : undefined}
      role="dialog"
      aria-label="Tile details"
      className={cn(
        'bg-popover text-popover-foreground shadow-window absolute z-20 flex flex-col overflow-hidden rounded-lg border text-sm',
        !onUnpin && 'pointer-events-none'
      )}
      style={detailsPosition(frame, bounds)}
    >
      <div className="bg-card text-muted-foreground flex shrink-0 items-center gap-2 border-b py-1 pr-1 pl-3 text-xs font-medium tabular-nums">
        <PixelPin className={cn('size-4', onUnpin && 'text-primary')} />
        <span className="flex-1">{address.label}</span>
        {onUnpin ? (
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            className="max-sm:size-10"
            aria-label="Unpin tile"
            title="Unpin tile (Escape)"
            onClick={onUnpin}
          >
            <XIcon />
          </Button>
        ) : (
          <span className="p-1">Click to pin</span>
        )}
      </div>
      <div className="flex min-h-0 flex-col gap-2 overflow-y-auto overscroll-contain p-3 [overflow-wrap:anywhere]">
        {tip?.hidden ? <Badge variant="secondary">Secret</Badge> : null}
        {tip?.label && !carrier ? (
          <p className="text-muted-foreground text-xs font-semibold">
            {tip.label}
          </p>
        ) : null}
        {sections.map((section, index) => (
          <div
            key={index}
            className={cn('shrink-0', index > 0 && 'border-t pt-2')}
          >
            {section}
          </div>
        ))}
      </div>
    </div>
  )
}

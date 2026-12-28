import { XIcon } from '@phosphor-icons/react'
import { PixelPin } from '@seed-seeker/design/spd/pixel-icons'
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
import { Kbd } from '@seed-seeker/design/ui/kbd'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@seed-seeker/design/ui/popover'
import { useRef, useState } from 'react'
import type { MapInspection } from './item-inspection'
import { MapItemPicture } from './MapItemPicture'
import { MobPortrait } from './MobPortrait'
import {
  type MapPlace,
  mapPlaces,
  matchesPlace,
  type PlaceGroup,
  tileAddress,
} from './map-places'
import type { MapBundle } from './types'

function PlaceRow({ place, bundle }: { place: MapPlace; bundle: MapBundle }) {
  const address = tileAddress(place.inspection.cell, bundle.map.width)
  return (
    <ComboboxItem
      value={place}
      className="min-h-11 cursor-pointer gap-2.5 py-1 pr-2"
    >
      <span className="grid size-9 shrink-0 place-items-center">
        {place.item ? (
          <MapItemPicture item={place.item} />
        ) : place.portrait ? (
          <MobPortrait bundle={bundle} detail={place.portrait} still />
        ) : (
          <PixelPin className="text-muted-foreground size-4" />
        )}
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="font-medium">{place.label}</span>
        {place.note ? (
          <span className="text-muted-foreground text-xs">{place.note}</span>
        ) : null}
      </span>
      <span className="text-muted-foreground shrink-0 text-xs tabular-nums">
        <span aria-hidden>
          {address.column}, {address.row}
        </span>
        <span className="sr-only">{address.label}</span>
      </span>
    </ComboboxItem>
  )
}

/** Build the index on demand so opening a map only pays for drawing it. */
export function MapLocator({
  bundle,
  onLocate,
  focusMap,
}: {
  bundle: MapBundle
  onLocate: (inspection: MapInspection) => void
  focusMap: () => void
}) {
  const [groups, setGroups] = useState<PlaceGroup[] | null>(null)
  const located = useRef(false)
  return (
    <Popover
      modal
      open={groups !== null}
      onOpenChange={(open) => setGroups(open ? mapPlaces(bundle.map) : null)}
    >
      <PopoverTrigger asChild>
        <Button
          type="button"
          variant="secondary"
          aria-keyshortcuts="/"
          className="max-sm:h-11 max-sm:gap-1 max-sm:px-2"
        >
          <PixelPin className="size-4" />
          Locate
          <Kbd aria-hidden className="hidden h-5 min-w-5 px-1 sm:inline-flex">
            /
          </Kbd>
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        side="top"
        collisionPadding={8}
        aria-label="Locate on this map"
        className="max-h-[min(28rem,var(--radix-popover-content-available-height))] w-[min(24rem,calc(100vw-1rem))] gap-0 overflow-hidden p-0"
        onOpenAutoFocus={(event) => {
          if (window.matchMedia('(pointer: coarse)').matches) {
            // Leave room for browsing until the search field is tapped.
            event.preventDefault()
            if (event.currentTarget instanceof HTMLElement)
              event.currentTarget.focus()
          }
        }}
        onCloseAutoFocus={(event) => {
          if (located.current) {
            event.preventDefault()
            located.current = false
            focusMap()
          }
        }}
      >
        {groups ? (
          <Combobox<MapPlace>
            inline
            open
            autoHighlight
            items={groups}
            filter={matchesPlace}
            onValueChange={(place) => {
              if (!place) return
              located.current = true
              onLocate(place.inspection)
              setGroups(null)
            }}
          >
            <div className="flex min-h-0 flex-col">
              <div className="flex shrink-0 items-center gap-1 border-b p-2">
                <ComboboxInput
                  showTrigger={false}
                  showClear
                  aria-label="Search this map"
                  placeholder="Item, creature, plant or trap"
                  className="h-10 min-w-0 flex-1 max-sm:[&_input]:text-base"
                />
                <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  aria-label="Dismiss map search"
                  onClick={() => setGroups(null)}
                >
                  <XIcon />
                </Button>
              </div>
              <ComboboxEmpty className="flex px-4 py-6 empty:hidden">
                {groups.length
                  ? 'Nothing on this floor matches your search.'
                  : 'This floor has no objects to inspect.'}
              </ComboboxEmpty>
              <ComboboxList className="min-h-0 max-h-none scroll-pt-8 px-1 pb-1">
                {(group: PlaceGroup) => (
                  <ComboboxGroup key={group.value} items={group.items}>
                    <ComboboxLabel className="bg-popover sticky top-0 z-10 flex justify-between border-b py-1.5 font-semibold">
                      {group.value}
                      <span className="text-xs font-normal">Column, row</span>
                    </ComboboxLabel>
                    <ComboboxCollection>
                      {(place: MapPlace) => (
                        <PlaceRow
                          key={place.value}
                          place={place}
                          bundle={bundle}
                        />
                      )}
                    </ComboboxCollection>
                  </ComboboxGroup>
                )}
              </ComboboxList>
            </div>
          </Combobox>
        ) : null}
      </PopoverContent>
    </Popover>
  )
}

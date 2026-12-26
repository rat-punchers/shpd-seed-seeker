import {
  CheckIcon,
  PencilSimpleIcon,
  PlusIcon,
  XIcon,
} from '@phosphor-icons/react'
import { Sprite } from '@seed-seeker/design/spd/sprite'
import { Button } from '@seed-seeker/design/ui/button'
import { Toggle } from '@seed-seeker/design/ui/toggle'
import { useStore } from '@tanstack/react-store'
import { $query } from '../../../app/store/query'
import type { FloorRequirement } from '../../../engine/types'
import {
  FARMING_FLOORS,
  isFarmingRequirement,
} from '../../../shared/game/floor-requirements'
import { STAIRS_ICON } from '../../../shared/ui/game-icons'
import { availableFloors, removeFloorRequirement, toggleFarming } from './edit'
import { FloorFilterDialog } from './FloorFilterDialog'
import { HelpNote, SettingCaption, SettingsDetails } from './parts'
import { roomName } from './RoomPicker'

const NO_FLOORS: readonly FloorRequirement[] = []

function filterSummary({ feeling, rooms, any_rooms }: FloorRequirement) {
  return [
    feeling ? `${feeling === 'none' ? 'normal' : feeling} floor` : '',
    rooms?.map(roomName).join(' and '),
    any_rooms?.map(roomName).join(' or '),
  ]
    .filter(Boolean)
    .join(' · ')
}

function FloorFilter({
  floor,
  floors,
}: {
  floor: FloorRequirement
  floors: readonly FloorRequirement[]
}) {
  const summary = filterSummary(floor)
  return (
    <li
      className="flex min-w-0 items-center gap-1"
      data-floor-requirement={floor.depth}
    >
      <FloorFilterDialog
        floor={floor}
        depths={availableFloors(floors, floor.depth)}
      >
        <Button
          type="button"
          variant="ghost"
          data-floor-choice={floor.depth}
          aria-label={`Edit floor ${floor.depth} filter, ${summary}`}
          className="h-auto min-h-11 min-w-0 flex-1 justify-between px-1.5 py-1 text-left whitespace-normal"
        >
          <span className="flex min-w-0 flex-col">
            <span>Floor {floor.depth}</span>
            <span className="text-muted-foreground line-clamp-2 text-xs font-normal">
              {summary}
            </span>
          </span>
          <PencilSimpleIcon className="text-muted-foreground" />
        </Button>
      </FloorFilterDialog>
      <Button
        type="button"
        variant="ghost"
        size="icon"
        className="text-muted-foreground hover:text-destructive pointer-coarse:size-11"
        aria-label={`Remove floor ${floor.depth} requirement`}
        onClick={() => removeFloorRequirement(floor.depth)}
      >
        <XIcon />
      </Button>
    </li>
  )
}

/** Never replace a custom filter when turning on a farming shortcut. */
export function FarmingFloors() {
  const floors =
    useStore($query, (query) => query.floorRequirements) ?? NO_FLOORS
  const others = floors.filter((floor) => !isFarmingRequirement(floor))
  const occupied = FARMING_FLOORS.filter((depth) =>
    others.some((floor) => floor.depth === depth)
  )
  const available = availableFloors(floors)
  return (
    <SettingsDetails
      title="Rooms and feelings"
      icon={<Sprite sprite={STAIRS_ICON} scale={1} />}
      count={floors.length}
      summary={
        floors.length
          ? `Floor${floors.length === 1 ? '' : 's'} ${floors.map((floor) => floor.depth).join(', ')}`
          : 'No filters'
      }
    >
      <fieldset className="flex min-w-0 flex-col gap-2" data-farming-floors>
        <legend className="mb-1 flex items-center gap-1 text-sm font-medium">
          <span>Ring of Wealth farming floors</span>
          <HelpNote label="About Ring of Wealth farming floors">
            Dark floor with a garden. Secret gardens also count. Add the Ring of
            Wealth separately if you need the ring.
          </HelpNote>
        </legend>
        <div className="grid grid-cols-3 gap-1.5">
          {FARMING_FLOORS.map((depth) => {
            const selected = floors.some(
              (floor) => floor.depth === depth && isFarmingRequirement(floor)
            )
            return (
              <Toggle
                key={depth}
                type="button"
                variant="outline"
                data-floor-choice={selected ? depth : undefined}
                className="gap-1 px-1 pointer-coarse:min-h-11"
                pressed={selected}
                disabled={occupied.includes(depth)}
                onPressedChange={() => toggleFarming(depth)}
              >
                {selected ? (
                  <CheckIcon className="size-3.5" aria-hidden />
                ) : null}
                Floor {depth}
              </Toggle>
            )
          })}
        </div>
        {occupied.length ? (
          <SettingCaption>
            Remove a custom filter below to use its floor for farming.
          </SettingCaption>
        ) : null}
      </fieldset>
      {others.length > 0 ? (
        <ul
          className="flex min-w-0 flex-col divide-y"
          aria-label="Other floor requirements"
        >
          {others.map((floor) => (
            <FloorFilter key={floor.depth} floor={floor} floors={floors} />
          ))}
        </ul>
      ) : null}
      <FloorFilterDialog depths={available}>
        <Button type="button" variant="outline" disabled={!available.length}>
          <PlusIcon data-icon="inline-start" />
          {available.length
            ? 'Add floor filter'
            : 'All regular floors filtered'}
        </Button>
      </FloorFilterDialog>
    </SettingsDetails>
  )
}

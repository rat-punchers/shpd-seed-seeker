import { XIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  ROOM_TYPES,
  type RoomType,
} from '../../../shared/game/floor-requirements'
import { GroupedPicker, type PickerGroup } from '../sheet/GroupedPicker'

export const roomName = (room: RoomType) =>
  room.replaceAll('_', ' ').replace(' deco ', ' decoration ')

interface RoomChoice {
  value: RoomType
  label: string
}

function roomGroup(room: RoomType): string {
  if (room.startsWith('secret_')) return 'Secret rooms'
  if (room.startsWith('quest_')) return 'Quests'
  if (room.startsWith('standard_')) return 'Standard rooms'
  if (room.startsWith('connection_')) return 'Connections'
  return 'Special rooms'
}

// The engine also reports boss and mine layouts. They can occur only on
// floors the query cannot address. Imported IDs remain visible and removable.
const regularRooms = ROOM_TYPES.filter(
  (room) =>
    !room.startsWith('standard_mine_') &&
    !room.startsWith('standard_sewer_boss_') &&
    !room.endsWith('_goo') &&
    room !== 'secret_rat_king' &&
    room !== 'secret_mine'
)

const roomGroups = (): PickerGroup<RoomChoice>[] => {
  return [
    'Special rooms',
    'Secret rooms',
    'Quests',
    'Standard rooms',
    'Connections',
  ].map((value) => ({
    value,
    items: regularRooms
      .filter((room) => roomGroup(room) === value)
      .sort()
      .map((room) => {
        const text = roomName(room)
        return {
          value: room,
          label: text.charAt(0).toUpperCase() + text.slice(1),
        }
      }),
  }))
}

export function RoomPicker({
  label,
  rooms = [],
  onChange,
}: {
  label: string
  rooms?: readonly RoomType[]
  onChange: (next: RoomType[]) => void
}) {
  const toggle = (room: RoomType) =>
    onChange(
      rooms.includes(room)
        ? rooms.filter((value) => value !== room)
        : [...rooms, room]
    )
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <span className="text-sm font-semibold">{label}</span>
      <GroupedPicker<RoomChoice>
        label={label}
        face={
          <span className="text-muted-foreground flex-1 truncate">
            {rooms.length
              ? `${rooms.length} room${rooms.length === 1 ? '' : 's'} selected`
              : 'Choose rooms…'}
          </span>
        }
        groups={roomGroups}
        value={(groups) =>
          groups.flatMap(({ items }) =>
            items.filter(({ value }) => rooms.includes(value))
          )
        }
        keepOpen={() => true}
        onPick={({ value }) => toggle(value)}
        searchPlaceholder="Search rooms…"
        emptyText="No matching rooms."
      />
      {rooms.length ? (
        <ul className="flex flex-wrap gap-1">
          {rooms.map((room) => (
            <li key={room} className="min-w-0">
              <Button
                type="button"
                variant="secondary"
                size="sm"
                aria-label={`Remove ${roomName(room)} from ${label.toLowerCase()}`}
                className="h-auto min-h-8 max-w-full whitespace-normal"
                onClick={() => toggle(room)}
              >
                {roomName(room)}
                <XIcon data-icon="inline-end" />
              </Button>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  )
}

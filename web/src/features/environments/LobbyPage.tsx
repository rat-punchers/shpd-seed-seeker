import {
  ArrowsClockwiseIcon,
  BinocularsIcon,
  ChartBarIcon,
  MagnifyingGlassIcon,
  TreasureChestIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import {
  NativeSelect,
  NativeSelectOption,
} from '@seed-seeker/design/ui/native-select'
import { useState } from 'react'
import { SHPD_VERSION } from '../../engine/constants'
import { matchesSearch } from '../../shared/matches-search'
import { useMediaQuery } from '../../shared/ui/use-media-query'
import { CommunityStats } from './CommunityStats'
import {
  type CommunitySnapshot,
  groupFinds,
  roomHelpers,
  type SearchSummary,
} from './community'
import { EmptyCommunity, VersionChanged } from './EmptyCommunity'
import type { PublicSearchListing } from './protocol'
import { FindRow, RoomRow } from './SearchRows'
import type { useCommunity } from './use-community'

type View = 'rooms' | 'finds' | 'stats'

interface LobbyProps extends ReturnType<typeof useCommunity> {
  ownRoom?: string
  onHost: () => void
  onHelp: (room: PublicSearchListing) => void
}

function includes(
  row: { title: string; summary?: SearchSummary },
  term: string
) {
  const { title, summary } = row
  if (!term) return true
  const fields = [title, summary?.target, ...(summary?.challenges ?? [])]
  for (const seed of summary?.seeds ?? [])
    fields.push(seed.code, seed.code.replaceAll('-', ''))
  return matchesSearch(fields.join(' '), term)
}

function Results({
  view,
  data,
  ownRoom,
  onHelp,
  onHost,
  onFinds,
  loading,
  loadOlder,
  olderFailed,
}: Pick<
  LobbyProps,
  'ownRoom' | 'onHelp' | 'onHost' | 'loading' | 'loadOlder' | 'olderFailed'
> & {
  data: CommunitySnapshot
  view: View
  onFinds: () => void
}) {
  const small = useMediaQuery('(max-width: 399px)')
  const [term, setTerm] = useState('')
  const [filter, setFilter] = useState('all')
  if (data.shpdVersion && data.shpdVersion !== SHPD_VERSION)
    return <VersionChanged shpdVersion={data.shpdVersion} />
  const needle = term.trim()
  const rooms = data.searches.filter((room) => {
    if (!includes(room, needle)) return false
    if (filter === 'running') return room.searching
    if (filter === 'help') return room.searching && !roomHelpers(room)
    if (filter === 'found') return !!room.summary?.matches
    return true
  })
  const finds =
    view === 'finds'
      ? groupFinds(data.finds.filter((row) => includes(row, needle)))
      : []
  const isRooms = view === 'rooms'
  if (!(isRooms ? data.searches : data.finds).length)
    return (
      <EmptyCommunity
        rooms={isRooms}
        hasFinds={!!data.finds.length}
        onHost={onHost}
        onFinds={onFinds}
      />
    )
  return (
    <div className="grid min-w-0 gap-3">
      <div className="flex min-w-0 items-center gap-2">
        <div className="relative min-w-0 flex-1">
          <MagnifyingGlassIcon
            aria-hidden
            className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
          />
          <Input
            type="search"
            aria-label="Filter by title, item or seed"
            placeholder={
              isRooms
                ? small
                  ? 'Title or item'
                  : 'Search by title or item'
                : 'Search by item or seed code'
            }
            className="h-10 min-w-0 pl-9"
            value={term}
            onChange={(event) => setTerm(event.target.value)}
          />
        </div>
        {isRooms && (
          <NativeSelect
            aria-label="Search status"
            className="w-[7.5rem] sm:w-36"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
          >
            <NativeSelectOption value="all">All searches</NativeSelectOption>
            <NativeSelectOption value="running">Searching</NativeSelectOption>
            <NativeSelectOption value="help">No helpers</NativeSelectOption>
            <NativeSelectOption value="found">Has finds</NativeSelectOption>
          </NativeSelect>
        )}
      </div>
      {!isRooms && (
        <p className="text-xs text-muted-foreground">
          These seeds are for Shattered Pixel Dungeon {SHPD_VERSION} only. The
          list resets with every game update, including patches.
          {loadOlder && ' Filters apply to loaded finds.'}
        </p>
      )}
      {!(isRooms ? rooms : finds).length ? (
        <div className="grid justify-items-center gap-3 py-10">
          <p role="status">No matches for these filters.</p>
          <Button
            variant="outline"
            onClick={() => {
              setTerm('')
              setFilter('all')
            }}
          >
            Clear filters
          </Button>
        </div>
      ) : (
        <ul
          aria-label={isRooms ? 'Public searches' : 'Found seeds'}
          className="grid min-w-0 gap-2.5"
        >
          {isRooms
            ? rooms.map((room) => (
                <RoomRow
                  key={room.room}
                  room={room}
                  own={room.room === ownRoom}
                  onHelp={room.room === ownRoom ? onHost : () => onHelp(room)}
                />
              ))
            : finds.map((find) => (
                <FindRow
                  key={find.id ?? find.summary.run}
                  find={find}
                  now={data.now}
                />
              ))}
        </ul>
      )}
      {!isRooms && loadOlder && (
        <div className="grid justify-items-center gap-2">
          {olderFailed && <p role="alert">Couldn’t load older finds.</p>}
          <Button
            variant="outline"
            disabled={loading}
            onClick={() => void loadOlder()}
          >
            {olderFailed ? 'Retry loading older finds' : 'Load older finds'}
          </Button>
        </div>
      )}
    </div>
  )
}

export function LobbyPanel({
  data,
  failed,
  loading,
  refresh,
  ...actions
}: LobbyProps) {
  const [selected, setSelected] = useState<View>('rooms')
  const desktop = useMediaQuery('(min-width: 60rem)')
  const view = desktop && selected === 'stats' ? 'rooms' : selected
  return (
    <div className="community-layout">
      <section
        className="grid min-w-0 content-start gap-4"
        aria-label="Browse community"
      >
        <div className="flex min-w-0 items-center gap-1 border-b">
          <fieldset
            className="community-views flex min-w-0 flex-1"
            aria-label="Community views"
          >
            <button
              type="button"
              aria-pressed={view === 'rooms'}
              onClick={() => setSelected('rooms')}
            >
              <BinocularsIcon aria-hidden weight="duotone" />
              Searches{data && <span>{data.searches.length}</span>}
            </button>
            <button
              type="button"
              aria-pressed={view === 'finds'}
              onClick={() => setSelected('finds')}
            >
              <TreasureChestIcon aria-hidden weight="duotone" />
              {desktop ? 'Found seeds' : 'Finds'}
              {data && (
                <span>
                  {data.finds.reduce((n, f) => n + f.summary.seeds.length, 0)}
                  {data.before ? '+' : ''}
                </span>
              )}
            </button>
            {!desktop && (
              <button
                type="button"
                aria-pressed={view === 'stats'}
                onClick={() => setSelected('stats')}
              >
                <ChartBarIcon aria-hidden weight="duotone" />
                Stats
              </button>
            )}
          </fieldset>
          <Button
            variant="ghost"
            size="icon-lg"
            className="text-muted-foreground"
            aria-label="Refresh community"
            title="Refresh community"
            disabled={loading}
            onClick={() => void refresh()}
          >
            <ArrowsClockwiseIcon
              className={`size-5 ${loading ? 'motion-safe:animate-spin' : ''}`}
            />
          </Button>
        </div>
        {failed && (
          <div
            role="alert"
            className="stone flex flex-wrap items-center justify-between gap-3 border bg-card p-4 text-warning"
          >
            <p>
              {data
                ? 'Refresh failed. Showing the last update.'
                : 'Public searches are unavailable on this host.'}
            </p>
            <Button
              variant="outline"
              onClick={() => void refresh()}
              disabled={loading}
            >
              Retry
            </Button>
          </div>
        )}
        {!data && !failed && (
          <p role="status" className="p-6 text-center">
            Loading community…
          </p>
        )}
        {data &&
          (view === 'stats' ? (
            <CommunityStats data={data} />
          ) : (
            <Results
              key={view}
              view={view}
              loading={loading}
              data={data}
              {...actions}
              onFinds={() => setSelected('finds')}
            />
          ))}
      </section>
      {desktop && data && <CommunityStats data={data} />}
    </div>
  )
}

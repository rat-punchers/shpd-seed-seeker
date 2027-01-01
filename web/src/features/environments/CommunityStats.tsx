import {
  ChartLineUpIcon,
  TrophyIcon,
  UsersThreeIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import { compactNumber, formatRate } from '../../shared/format'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import { CharacterSprite } from './CharacterSprite'
import {
  type CommunitySnapshot,
  type Contribution,
  MAX_PUBLIC_RATE,
  roomHelpers,
} from './community'
import { ProfileDialog } from './ProfileDialog'
import { $profile, alias } from './profile'
import { SpeedGraph } from './SpeedGraph'

export function totals(data?: CommunitySnapshot) {
  const rooms = data?.searches ?? []
  const active = rooms.filter((room) => room.searching)
  const rate = Math.min(
    MAX_PUBLIC_RATE,
    active.reduce(
      (sum, room) =>
        sum + Math.min(MAX_PUBLIC_RATE, Math.max(0, room.summary?.rate ?? 0)),
      0
    )
  )
  const helpers = rooms.reduce((sum, room) => sum + roomHelpers(room), 0)
  const reporting = active.filter((room) => room.summary).length
  return { rate, helpers, running: active.length, reporting }
}

const rateLabel = (value: number) => formatRate(value).replace('/s', '')
function Leaderboard({ leaders }: { leaders: Contribution[] }) {
  const profile = useStore($profile)
  const [expanded, setExpanded] = useState(false)
  const count = expanded ? leaders.length : 5
  const rank = leaders.findIndex((row) => row.id === profile?.id)
  return (
    <section className="community-panel stone bg-card" aria-label="Leaderboard">
      <h3 className="flex items-center gap-2 font-pixel text-px-1">
        <TrophyIcon
          weight="duotone"
          className="size-6 text-warning"
          aria-hidden
        />
        All-time leaderboard
      </h3>
      <p className="mt-1 text-xs text-muted-foreground">
        Seeds tested by helpers
      </p>
      {leaders.length ? (
        <ol className="mt-2 grid divide-y border-t">
          {leaders.slice(0, count).map(({ id, tested }, i) => (
            <li key={id} className="flex min-h-12 items-center gap-2 py-1.5">
              <span
                className={`w-5 text-center font-pixel text-px-1 ${i < 3 ? 'text-warning' : 'text-muted-foreground'}`}
              >
                {i + 1}
              </span>
              <CharacterSprite id={id} />
              <span
                className={`min-w-0 flex-1 leading-tight font-semibold ${profile?.id === id ? 'text-primary' : ''}`}
              >
                {alias(id)}
                {profile?.id === id ? ' (you)' : ''}
              </span>
              <span
                title={tested.toLocaleString()}
                className="font-mono font-semibold tabular-nums"
              >
                {compactNumber(tested)}
              </span>
            </li>
          ))}
        </ol>
      ) : (
        <div className="grid justify-items-center gap-2 py-5 text-center">
          <ItemSprite art={{ cell: 18 }} size={48} />
          <p className="font-semibold">No scores yet</p>
          <p className="max-w-64 text-muted-foreground">
            Link a profile and help a public search to earn a spot here.
          </p>
        </div>
      )}
      {leaders.length > 5 && (
        <Button
          className="w-full"
          variant="ghost"
          onClick={() => setExpanded(!expanded)}
        >
          {expanded ? 'Show top five' : `View top ${leaders.length} helpers`}
        </Button>
      )}
      <div className="mt-1 flex flex-wrap items-center justify-between gap-1 border-t pt-2 text-xs text-muted-foreground">
        {rank >= 0
          ? `Your rank #${rank + 1}`
          : profile
            ? 'Your profile'
            : 'Helping as a guest'}
        <ProfileDialog compact />
      </div>
    </section>
  )
}

export function CommunityStats({ data }: { data: CommunitySnapshot }) {
  const { rate, running, helpers, reporting } = totals(data)
  return (
    <aside className="grid min-w-0 grid-cols-[minmax(0,1fr)] content-start gap-4">
      <section
        aria-label="Community activity"
        className="community-panel stone bg-card"
      >
        <h3 className="flex items-center gap-2 font-pixel text-px-1">
          <ChartLineUpIcon
            weight="duotone"
            className="size-6 text-primary"
            aria-hidden
          />
          Search speed
        </h3>
        <p className="mt-2 flex items-baseline gap-2">
          <strong className="font-pixel text-px-2 font-normal text-primary">
            {running && !reporting ? '—' : rateLabel(rate)}
          </strong>
          <span className="text-muted-foreground">seeds/sec</span>
        </p>
        {reporting < running && (
          <p className="text-xs text-muted-foreground">
            {reporting} of {running} searches reporting speed
          </p>
        )}
        <SpeedGraph
          history={data.history}
          now={data.now}
          active={running > 0}
        />
        <div className="mt-3 flex justify-between gap-2 border-t pt-3">
          <span className="flex items-center gap-2">
            <span
              className={`size-2 rounded-full ${running ? 'bg-primary' : 'bg-muted-foreground'}`}
            />
            {running} running
          </span>
          <span className="flex items-center gap-1.5">
            <UsersThreeIcon
              className="size-5 text-primary"
              weight="duotone"
              aria-hidden
            />
            {helpers} {helpers === 1 ? 'helper' : 'helpers'}
          </span>
        </div>
      </section>
      <Leaderboard leaders={data.leaders} />
    </aside>
  )
}

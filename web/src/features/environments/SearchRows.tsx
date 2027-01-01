import {
  CaretDownIcon,
  CheckIcon,
  CopyIcon,
  GaugeIcon,
  MagnifyingGlassIcon,
  UsersThreeIcon,
} from '@phosphor-icons/react'
import { PixelMap } from '@seed-seeker/design/spd/pixel-icons'
import { Button } from '@seed-seeker/design/ui/button'
import { useState } from 'react'
import { setMode } from '../../app/store/mode'
import { compactNumber, formatRate } from '../../shared/format'
import { challenges, getItem } from '../../shared/game/catalog'
import { itemArt } from '../../shared/sprites/sprites'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import { seedPath } from '../analyze/seed-link'
import { openSeed } from '../analyze/sessions'
import {
  DAY,
  type Discovery,
  HOUR,
  type PublicSeed,
  roomHelpers,
  type SearchSummary,
} from './community'
import { validTimestamp } from './community-snapshot'
import type { PublicSearchListing } from './protocol'

function Target({
  title,
  summary,
}: {
  title: string
  summary?: SearchSummary
}) {
  const item = summary?.item && getItem(summary.item)
  const label =
    title === 'Community seed hunt' && summary ? summary.target : title
  const detail = [
    summary?.target !== label && summary?.target,
    summary?.depth &&
      (summary.depth === 1
        ? 'Floor 1'
        : `Floors\u00a01–\u2060${summary.depth}`),
    summary?.challenges.length === 1
      ? challenges.find((c) => c.value === summary.challenges[0])?.label
      : summary?.challenges.length && `${summary.challenges.length} challenges`,
  ]
    .filter(Boolean)
    .join(' · ')
  return (
    <div className="flex min-w-0 items-center gap-3">
      <span className="community-item">
        {item ? (
          <ItemSprite art={itemArt(item.sprite)} size={48} />
        ) : (
          <PixelMap className="size-8" />
        )}
      </span>
      <div className="min-w-0 wrap-anywhere">
        <h4 className="font-pixel text-px-1">{label}</h4>
        {detail && (
          <p className="mt-0.5 text-[13px] leading-snug text-muted-foreground">
            {detail}
          </p>
        )}
      </div>
    </div>
  )
}

function SeedAction({
  seed,
  summary,
}: {
  seed: PublicSeed
  summary: SearchSummary
}) {
  const [copy, setCopy] = useState<'ready' | 'copied' | 'manual'>('ready')
  const replay = {
    seed: seed.code,
    trinket: seed.trinket,
    challenges: challenges
      .filter((c) => summary.challenges.includes(c.value))
      .map((c) => c.value),
  }
  async function copyCode() {
    try {
      await navigator.clipboard.writeText(seed.code)
      setCopy('copied')
    } catch {
      setCopy('manual')
    }
  }
  return (
    <div className="flex flex-wrap items-center gap-1">
      <code className="mr-auto font-mono font-semibold tracking-wide select-all">
        {seed.code}
      </code>
      <Button
        variant="ghost"
        size="icon"
        aria-label={copy === 'copied' ? 'Copied' : `Copy ${seed.code}`}
        onClick={copyCode}
      >
        {copy === 'copied' ? (
          <CheckIcon className="text-primary" />
        ) : (
          <CopyIcon />
        )}
      </Button>
      <Button variant="outline" className="gap-1 px-2" size="sm" asChild>
        <a
          href={seedPath(replay)}
          aria-label={`Analyze ${seed.code}`}
          onClick={(event) => {
            if (
              event.metaKey ||
              event.ctrlKey ||
              event.shiftKey ||
              event.altKey
            )
              return
            event.preventDefault()
            setMode('analyze')
            void openSeed(replay)
          }}
        >
          <MagnifyingGlassIcon aria-hidden />
          Analyze
        </a>
      </Button>
      {copy === 'manual' && (
        <p role="status" className="w-full text-xs text-muted-foreground">
          Select the seed code to copy it manually.
        </p>
      )}
    </div>
  )
}

function SeedLinks({
  summary,
  preview = false,
}: {
  summary: SearchSummary
  preview?: boolean
}) {
  return (
    <div className="mt-3 grid gap-1 border-t pt-2">
      {preview && summary.matches > summary.seeds.length && (
        <p className="text-xs text-muted-foreground">
          Latest {summary.seeds.length} of {compactNumber(summary.matches)}{' '}
          matches
        </p>
      )}
      {summary.seeds.map((seed) => (
        <SeedAction key={seed.code} seed={seed} summary={summary} />
      ))}
    </div>
  )
}

export function RoomRow({
  room,
  onHelp,
  own,
}: {
  room: PublicSearchListing
  onHelp: () => void
  own: boolean
}) {
  const [open, setOpen] = useState(false)
  const { summary, searching } = room
  const helpers = roomHelpers(room)
  const status = searching
    ? 'Searching'
    : summary?.phase === 'completed'
      ? 'Completed'
      : summary?.phase === 'paused'
        ? 'Paused'
        : 'Waiting'
  const found = summary?.matches ?? 0
  const hasSeeds = Boolean(summary?.seeds.length)
  return (
    <li className="community-row stone bg-card">
      <div className="grid min-w-0 grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-2">
        <div className="col-span-2 min-w-0 sm:col-span-1">
          <Target title={room.title} summary={summary} />
        </div>
        <div className="col-start-2 row-start-2 sm:row-span-2 sm:row-start-1">
          <Button
            onClick={onHelp}
            className="min-w-18 px-3 sm:min-w-23"
            variant={room.searching && !own ? 'default' : 'outline'}
            aria-label={
              own
                ? 'Manage your room'
                : `${searching ? 'Help' : 'Join'} ${room.title}`
            }
          >
            {own ? 'Manage' : searching ? 'Help' : 'Join'}
          </Button>
        </div>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground sm:ml-[4.25rem] sm:gap-x-2 min-[1152px]:gap-x-4 min-[1152px]:text-[13px]">
          <span
            className={`inline-flex items-center gap-1.5 font-semibold ${searching ? 'text-primary' : ''}`}
          >
            <span className="size-1.5 rounded-full bg-current" />
            {status}
          </span>
          <span
            className="inline-flex items-center gap-1"
            title={
              summary?.guild
                ? `${summary.guild} from the Seed Guild`
                : undefined
            }
          >
            <UsersThreeIcon className="size-4" aria-hidden weight="duotone" />
            {helpers} {helpers === 1 ? 'helper' : 'helpers'}
          </span>
          {summary && searching && (
            <span className="inline-flex items-center gap-1">
              <GaugeIcon className="size-4" aria-hidden />
              {formatRate(summary.rate)}
            </span>
          )}
          {summary && (
            <span
              className="max-[365px]:hidden"
              title={summary.tested.toLocaleString()}
            >
              {compactNumber(summary.tested)} tested
            </span>
          )}
          {hasSeeds ? (
            <button
              type="button"
              className="relative inline-flex items-center gap-1 font-semibold text-warning after:absolute after:-inset-x-1 after:-inset-y-2 hover:underline"
              aria-expanded={open}
              onClick={() => setOpen(!open)}
            >
              {compactNumber(found)} found{' '}
              <CaretDownIcon
                aria-hidden
                weight="bold"
                className={open ? 'rotate-180' : ''}
              />
            </button>
          ) : summary ? (
            <span>{compactNumber(found)} found</span>
          ) : null}
        </div>
      </div>
      {open && hasSeeds && summary && <SeedLinks summary={summary} preview />}
    </li>
  )
}

function ago(ms: number) {
  if (ms < 60_000) return 'Just now'
  if (ms < HOUR) return `${Math.floor(ms / 60_000)}m ago`
  if (ms < DAY) return `${Math.floor(ms / HOUR)}h ago`
  return `${Math.floor(ms / DAY)}d ago`
}

export function FindRow({ find, now }: { find: Discovery; now: number }) {
  return (
    <li className="community-row stone bg-card">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Target title={find.title} summary={find.summary} />
        {validTimestamp(find.foundAt) && (
          <time
            className="text-xs text-muted-foreground"
            dateTime={new Date(find.foundAt).toISOString()}
          >
            {ago(now - find.foundAt)}
          </time>
        )}
      </div>
      <SeedLinks summary={find.summary} />
    </li>
  )
}

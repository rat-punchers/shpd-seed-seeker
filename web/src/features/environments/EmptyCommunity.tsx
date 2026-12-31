import { Sprite } from '@seed-seeker/design/spd/sprite'
import { Button } from '@seed-seeker/design/ui/button'
import { SHPD_VERSION } from '../../engine/constants'
import { QUEST_NPCS } from '../analyze/report/art'

export function EmptyCommunity({
  rooms,
  hasFinds,
  onHost,
  onFinds,
}: {
  rooms: boolean
  hasFinds: boolean
  onHost: () => void
  onFinds: () => void
}) {
  return (
    <div className="community-empty grid justify-items-center gap-2 px-5 py-10 text-center sm:py-16">
      <span className="community-ghost mb-2">
        <Sprite
          sprite={rooms ? QUEST_NPCS.ghost : QUEST_NPCS.wandmaker}
          scale={4}
        />
      </span>
      <h3 className="font-pixel text-px-1">
        {rooms ? 'No public searches right now' : 'No finds yet'}
      </h3>
      <p className="max-w-72 text-muted-foreground">
        {rooms
          ? 'Start a room and invite other players to help you find a rare seed.'
          : `Seeds found in public searches for Shattered Pixel Dungeon ${SHPD_VERSION} will appear here.`}
      </p>
      {rooms && (
        <Button
          variant="outline"
          className="mt-2"
          onClick={hasFinds ? onFinds : onHost}
        >
          {hasFinds ? 'Browse found seeds' : 'Host the first search'}
        </Button>
      )}
    </div>
  )
}

export function VersionChanged({ shpdVersion }: { shpdVersion: string }) {
  return (
    <div className="community-empty grid justify-items-center gap-3 px-5 py-10 text-center">
      <p role="status" className="max-w-sm">
        Community now uses Shattered Pixel Dungeon {shpdVersion}. This tab uses{' '}
        {SHPD_VERSION}, which may generate different dungeons.
      </p>
      <Button onClick={() => location.reload()}>Reload Seed Seeker</Button>
    </div>
  )
}

import { Sprite } from '@seed-seeker/design/spd/sprite'
import type { QuestName } from '../../../engine/types'
import { useFilmFrame } from '../../../shared/ui/use-film-frame'
import { QUEST_NPC_FILMS, QUEST_NPCS, type SpriteFilm } from './art'

/** A looping idle film; holds its first frame under reduced motion. */
export function FilmSprite({
  film,
  scale = 2,
  label,
}: {
  film: SpriteFilm
  scale?: number
  /** Accessible name. Omit when a visible label sits next to the sprite. */
  label?: string
}) {
  const frame = useFilmFrame(film.frames.length, film.frameDurationMs)
  const sprite = film.frames[frame] ?? film.frames[0]
  return sprite ? <Sprite sprite={sprite} scale={scale} label={label} /> : null
}

/** Use the same dark backing for the translucent ghost on light surfaces. */
export function QuestSprite({
  quest,
  scale,
  animated,
}: {
  quest: QuestName
  scale?: number
  animated?: boolean
}) {
  const sprite = animated ? (
    <FilmSprite film={QUEST_NPC_FILMS[quest]} scale={scale} />
  ) : (
    <Sprite sprite={QUEST_NPCS[quest]} scale={scale} />
  )
  return quest === 'ghost' ? (
    <span className="ghost-sprite inline-flex shrink-0">{sprite}</span>
  ) : (
    sprite
  )
}

import type { CSSProperties } from 'react'
import characterSprites from '../../art/character-sprites.json'
import charactersUrl from '../../art/characters.png'
import { characterIndex } from './profile'

const CELL = 16

/** Idle sprite for the SHPD character in a helper's anonymous alias. */
export function CharacterSprite({
  id,
  size = 32,
}: {
  id: string
  /** Square box size in px; normal 16px sprites scale cleanly at multiples of 16. */
  size?: number
}) {
  const [x = 0, y = 0, width = CELL, height = CELL] =
    characterSprites.sprites[characterIndex(id)] ?? []
  const scale = size / Math.max(CELL, width, height)
  const outer: CSSProperties = {
    position: 'relative',
    width: `${size}px`,
    height: `${size}px`,
    display: 'inline-flex',
    alignItems: 'center',
    justifyContent: 'center',
    flex: '0 0 auto',
  }
  const inner: CSSProperties = {
    width: `${width * scale}px`,
    height: `${height * scale}px`,
    backgroundImage: `url(${charactersUrl})`,
    backgroundPosition: `${-x * scale}px ${-y * scale}px`,
    backgroundSize: `${characterSprites.width * scale}px auto`,
    imageRendering: 'pixelated',
  }
  return (
    <span aria-hidden style={outer}>
      <span style={inner} />
    </span>
  )
}

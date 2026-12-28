import type { ReactNode } from 'react'

/** Solid pixels, with no strokes to blur at inventory sizes. */
interface GlyphProps {
  className?: string
}

function Glyph({ className, children }: GlyphProps & { children: ReactNode }) {
  return (
    <svg
      aria-hidden
      viewBox="0 0 8 8"
      width="16"
      height="16"
      fill="currentColor"
      shapeRendering="crispEdges"
      className={className}
    >
      {children}
    </svg>
  )
}

/** The 8×8 Icons.SKULL silhouette with an opaque keyline over bright loot. */
export function PixelSkull({ className }: GlyphProps) {
  return (
    <Glyph className={className}>
      <path fill="#1c1414" d="M1 0h6v1h1v5H7v2H1V6H0V1h1z" />
      <path
        fillRule="evenodd"
        d="M2 1h4v1h1v3H6v2H5V6H3v1H2V5H1V2h1zM2 3v1h1V3zm3 0v1h1V3z"
      />
    </Glyph>
  )
}

export function PixelCheck({ className }: GlyphProps) {
  return (
    <Glyph className={className}>
      <path d="M7 1h1v2H7v1H6v1H5v1H4v1H2V6H1V5H0V3h1v1h1v1h2V4h1V3h1V2h1z" />
    </Glyph>
  )
}

/** A folded parchment with a trail and a red X. */
export function PixelMap({ className }: GlyphProps) {
  return (
    <svg
      aria-hidden
      viewBox="0 0 12 12"
      width="24"
      height="24"
      shapeRendering="crispEdges"
      className={className}
    >
      <path fill="#241f19" d="M2 1h3v1h2V1h3V0h2v10h-2v1H7v1H5v-1H2v1H0V2h2z" />
      <path fill="#ffeab2" d="M1 3h1V2h2v8H2v1H1zM8 2h2V1h1v8h-1v1H8z" />
      <path fill="#c7a268" d="M4 2h1v1h2V2h1v8H7v1H5v-1H4z" />
      <path fill="#806141" d="M2 8h1v1H2zm1-2h1v1H3zm2 1h1v1H5zm2-1h1v1H7z" />
      <path fill="#b62e20" d="M7 3h1v1h1V3h1v1H9v1h1v1H9V5H8v1H7V5h1V4H7z" />
    </svg>
  )
}

/** A cut stone for the effect's exact glow color, including black and white. */
export function PixelSpark({ color }: { color?: string }) {
  return (
    <Glyph className="size-4 shrink-0 text-primary">
      <path fill="#191e1b" d="M3 0h2v2h1v1h2v2H6v1H5v2H3V6H2V5H0V3h2V2h1z" />
      <path fill={color ?? 'currentColor'} d="M3 1h2v2h2v2H5v2H3V5H1V3h2z" />
      <path fill="#fff" fillOpacity=".7" d="M3 2h1v2H2V3h1z" />
    </Glyph>
  )
}

/** Any item source or effect. */
export function PixelAsterisk() {
  return (
    <Glyph className="size-4 shrink-0 text-muted-foreground">
      <path d="M3 0h2v8H3zM0 1h1v1h2v1h2V2h2V1h1v2H6v1H2V3H0zM0 5h2V4h4v1h2v2H7V6H5V5H3v1H1v1H0z" />
    </Glyph>
  )
}

/** The same pin marks the selected tile and the locator command. */
export function PixelPin({ className }: GlyphProps) {
  return (
    <Glyph className={className}>
      <path
        fillRule="evenodd"
        d="M2 0h4v1h1v4H6v1H5v2H3V6H2V5H1V1h1zM3 2v2h2V2z"
      />
    </Glyph>
  )
}

export function PixelPlay({ className }: GlyphProps) {
  return (
    <Glyph className={className}>
      <path d="M1 0h1v1h2v1h1v1h2v2H5v1H4v1H2v1H1z" />
    </Glyph>
  )
}

export function PixelPause({ className }: GlyphProps) {
  return (
    <Glyph className={className}>
      <path d="M1 1h2v6H1zm4 0h2v6H5z" />
    </Glyph>
  )
}

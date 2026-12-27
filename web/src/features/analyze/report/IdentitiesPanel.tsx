import { Sprite } from '@seed-seeker/design/spd/sprite'
import type { ReportIdentity, SeedReport } from '../../../engine/types/report'
import { CATALOG_ICON } from '../../../shared/ui/game-icons'
import { SpriteSlot } from './ItemSlot'

function IdentityGrid({
  label,
  entries,
  rings = false,
}: {
  label: string
  entries: ReportIdentity[]
  /**
   * Ring entries come in catalog ring order and their cell is already the
   * seed's gem, so the class glyph is the entry's position.
   */
  rings?: boolean
}) {
  return (
    <ul
      aria-label={label}
      className="grid grid-cols-4 gap-1 @min-[26rem]:grid-cols-6 @min-[51rem]:grid-cols-12"
    >
      {entries.map((entry, index) => {
        // The report already uses the game's casing for gems, potions and runes.
        const { appearance } = entry
        return (
          <li key={entry.name}>
            <SpriteSlot
              art={
                entry.icon
                  ? { cell: entry.spriteIndex, icon: entry.icon }
                  : rings
                    ? { cell: entry.spriteIndex, ringGlyph: index }
                    : { cell: entry.spriteIndex }
              }
              label={`${appearance} · ${entry.name}`}
              caption={appearance}
              identity={entry}
            />
          </li>
        )
      })}
    </ul>
  )
}

/** What each unidentified potion, scroll and ring looks like in this seed. */
export function IdentitiesPanel({ report }: { report: SeedReport }) {
  const { identities } = report
  return (
    <section
      data-identities
      aria-labelledby="identities-title"
      className="@container flex flex-col gap-2 border-b pb-4"
    >
      <div className="flex flex-wrap items-center gap-2">
        <Sprite sprite={CATALOG_ICON} />
        <h3 id="identities-title" className="font-pixel text-px-1">
          Identities
        </h3>
        <span className="text-muted-foreground text-sm">
          Select a potion, scroll or ring to identify it.
        </span>
      </div>
      <div className="flex flex-col divide-y gap-2 [&_ul]:py-1">
        <IdentityGrid label="Potions" entries={identities.potions} />
        <IdentityGrid label="Scrolls" entries={identities.scrolls} />
        <IdentityGrid label="Rings" entries={identities.rings} rings />
      </div>
    </section>
  )
}

import { ArrowRightIcon } from '@phosphor-icons/react'
import { Sprite } from '@seed-seeker/design/spd/sprite'
import type { ReactNode } from 'react'
import { getItem } from '../../shared/game/catalog'
import { enchantGlow } from '../../shared/sprites/glow'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import { WorkspaceHeading } from '../../shared/ui/WorkspaceHeading'
import { BLACKSMITH_TARGETS } from './report/art'
import { SeedForm } from './SeedForm'
import { ScreenshotSeedSection } from './screenshot/ScreenshotSeedSection'
import { openSeed } from './sessions'

export function SeedEntry() {
  return (
    <div
      id="seed-entry"
      className="mx-auto grid w-full max-w-[47rem] scroll-mt-(--seed-tabs-height) gap-3 px-4 py-5 sm:px-7"
    >
      <SeedForm />
      <ScreenshotSeedSection active />
    </div>
  )
}

/** These runs use the same real seed reports as the floor and map examples. */
function Example({
  seed,
  art,
  children,
}: {
  seed: string
  art: ReactNode
  children: ReactNode
}) {
  return (
    <button
      type="button"
      onClick={() => void openSeed({ seed })}
      className="group hover:bg-accent/50 flex w-full items-center gap-3 rounded-lg px-2 py-3 text-left transition-colors focus-visible:-outline-offset-2"
    >
      <span aria-hidden className="grid size-8 shrink-0 place-items-center">
        {art}
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-1">
        <span className="font-pixel text-px-1">{seed}</span>
        <span className="text-muted-foreground text-sm">{children}</span>
      </span>
      <ArrowRightIcon
        aria-hidden
        className="text-primary size-4 shrink-0 transition-transform group-hover:translate-x-0.5"
      />
    </button>
  )
}

export function AnalyzeWelcome() {
  const katana = getItem('katana')
  const gnoll = BLACKSMITH_TARGETS.gnoll?.film.frames[0]
  return (
    <div className="workbench">
      <WorkspaceHeading
        title="Explore a dungeon"
        description="See floor maps, identify potions and scrolls, and check quest rewards."
      />
      <SeedEntry />
      <section
        className="groove mx-4 border-t py-4 sm:mx-7"
        aria-labelledby="example-runs"
      >
        <h3 id="example-runs" className="mb-1 font-pixel text-px-1">
          Example runs
        </h3>
        <div className="divide-y">
          <Example
            seed="AAA-AAA-AAA"
            art={
              katana ? (
                <ItemSprite
                  art={{ cell: katana.sprite }}
                  glow={enchantGlow('Blazing')}
                />
              ) : null
            }
          >
            A statue on floor 7 wields a blazing katana.
          </Example>
          <Example
            seed="RZN-LKU-EFS"
            art={gnoll ? <Sprite sprite={gnoll} /> : null}
          >
            The blacksmith on floor 13 sends you into the Gnoll Mine.
          </Example>
        </div>
      </section>
    </div>
  )
}

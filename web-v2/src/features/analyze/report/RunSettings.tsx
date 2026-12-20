import { CheckIcon } from '@phosphor-icons/react'
import { Sprite } from '@seed-seeker/design/spd/sprite'
import {
  Alert,
  AlertDescription,
  AlertTitle,
} from '@seed-seeker/design/ui/alert'
import { Switch } from '@seed-seeker/design/ui/switch'
import { Toggle } from '@seed-seeker/design/ui/toggle'
import { useId } from 'react'
import type { ChallengeName, SeedReport } from '../../../engine/types'
import { challenges as challengeCatalog } from '../../../shared/game/catalog'
import {
  CHALLENGE_ICON,
  CHALLENGE_ON_ICON,
} from '../../../shared/ui/game-icons'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { BOSS_FILMS } from './art'

export interface RunSettingsChoice {
  busy: boolean
  error: string | null
  selectLorePages: (shown: boolean) => void
  selectChallenges: (challenges: ChallengeName[]) => void
}

const effects = {
  barren_land: 'Removes generated plants.',
  into_darkness: 'Adds torches to regular floors.',
  forbidden_runes: 'Halves the number of Scrolls of Upgrade that spawn.',
  badder_bosses: 'Adds more exposed wires on floor 15.',
} satisfies Partial<Record<ChallengeName, string>>

type EditableChallenge = keyof typeof effects

const editable = challengeCatalog.filter(
  (entry): entry is typeof entry & { value: EditableChallenge } =>
    Object.hasOwn(effects, entry.value)
)

function ChallengeArt({
  challenge,
  report,
}: {
  challenge: EditableChallenge
  report: SeedReport
}) {
  switch (challenge) {
    case 'barren_land':
      return <ItemSprite art={{ cell: 387 }} />
    case 'into_darkness':
      return <ItemSprite art={{ cell: 51 }} />
    case 'forbidden_runes': {
      const scroll = report.identities?.scrolls.find(
        (entry) => entry.name === 'Scroll of upgrade'
      )
      return (
        <ItemSprite
          art={{ cell: scroll?.spriteIndex ?? 304, icon: scroll?.icon }}
        />
      )
    }
    case 'badder_bosses': {
      const sprite = BOSS_FILMS[15]?.frames[0]
      return sprite ? <Sprite sprite={sprite} scale={1} /> : null
    }
  }
}

export function RunSettings({
  report,
  challenges,
  lorePages,
  choice,
}: {
  report: SeedReport
  challenges: readonly ChallengeName[]
  lorePages: boolean
  choice: RunSettingsChoice
}) {
  const id = useId()
  const enabled = editable.filter(({ value }) =>
    challenges.includes(value)
  ).length

  return (
    <div className="flex flex-col gap-4 border-b pb-4">
      <section
        aria-labelledby={`${id}-lore`}
        aria-busy={choice.busy}
        className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1"
      >
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <ItemSprite art={{ cell: 496 }} />
          <h3 id={`${id}-lore`} className="font-pixel text-px-1">
            Lore pages
          </h3>
          <p id={`${id}-lore-detail`} className="text-muted-foreground text-sm">
            A fresh journal adds guide and alchemy pages and can shift later
            loot.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Switch
            id={`${id}-show`}
            checked={lorePages}
            disabled={choice.busy}
            aria-describedby={`${id}-lore-detail`}
            onCheckedChange={choice.selectLorePages}
          />
          <label
            className="cursor-pointer py-2 text-sm font-medium"
            htmlFor={`${id}-show`}
          >
            Use a fresh journal
          </label>
        </div>
      </section>
      <section
        aria-labelledby={`${id}-challenges`}
        aria-busy={choice.busy}
        className="space-y-2"
      >
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <Sprite sprite={enabled > 0 ? CHALLENGE_ON_ICON : CHALLENGE_ICON} />
          <h3 id={`${id}-challenges`} className="font-pixel text-px-1">
            Challenges
          </h3>
          {enabled > 0 ? (
            <span
              className="text-primary text-sm font-semibold"
              aria-live="polite"
            >
              {enabled} active
            </span>
          ) : null}
          <p className="text-muted-foreground text-sm">
            Only challenges that affect floor generation are shown.
          </p>
        </div>
        <div className="grid grid-cols-1 gap-2 min-[380px]:grid-cols-2 xl:grid-cols-4">
          {editable.map(({ value, label }) => (
            <Toggle
              key={value}
              variant="outline"
              pressed={challenges.includes(value)}
              disabled={choice.busy}
              className="h-auto min-h-12 cursor-pointer justify-start gap-2 whitespace-normal px-2 py-2 text-left"
              onPressedChange={(enabled) =>
                choice.selectChallenges(
                  enabled
                    ? [...challenges, value]
                    : challenges.filter((entry) => entry !== value)
                )
              }
            >
              <span className="relative grid size-8 shrink-0 place-items-center">
                <ChallengeArt challenge={value} report={report} />
                {challenges.includes(value) ? (
                  <CheckIcon
                    aria-hidden
                    weight="bold"
                    className="bg-primary text-primary-foreground absolute -right-1 -bottom-1 size-4 rounded-sm p-0.5"
                  />
                ) : null}
              </span>
              <span className="flex min-w-0 flex-col gap-0.5">
                <span className="text-foreground leading-tight">{label}</span>
                <span className="text-muted-foreground text-xs font-normal leading-tight">
                  {effects[value]}
                </span>
              </span>
            </Toggle>
          ))}
        </div>
      </section>
      {choice.busy ? (
        <p role="status" className="text-muted-foreground text-sm">
          Regenerating floors…
        </p>
      ) : null}
      {choice.error ? (
        <Alert variant="destructive">
          <AlertTitle>Couldn’t update replay settings</AlertTitle>
          <AlertDescription>{choice.error}</AlertDescription>
        </Alert>
      ) : null}
    </div>
  )
}

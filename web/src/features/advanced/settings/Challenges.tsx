import { Sprite } from '@seed-seeker/design/spd/sprite'
import { Button } from '@seed-seeker/design/ui/button'
import { useStore } from '@tanstack/react-store'
import { $query } from '../../../app/store/query'
import type { ChallengeName } from '../../../engine/types'
import {
  challenges as challengeOptions,
  LEVEL_GEN_CHALLENGES,
} from '../../../shared/game/catalog'
import {
  CHALLENGE_ICON,
  CHALLENGE_ON_ICON,
} from '../../../shared/ui/game-icons'
import { patchQuery, toggleChallenge } from './edit'
import { SettingSwitch, SettingsDetails } from './parts'

const effects = {
  generation: 'Changes level generation.',
  bosses: 'Changes boss layouts.',
  unchanged: 'No effect on seed content.',
}

/** What enabling a challenge does to the seeds a search finds. */
export function challengeEffect(name: ChallengeName): string {
  if (name === 'badder_bosses') return effects.bosses
  return LEVEL_GEN_CHALLENGES.has(name) ? effects.generation : effects.unchanged
}

// Put choices that change the seed first. The others are still part of a run.
const groups = Object.values(effects).map((effect) => ({
  effect,
  choices: challengeOptions.filter(
    ({ value }) => challengeEffect(value) === effect
  ),
}))

/** The challenges a search simulates its runs with. */
export function Challenges() {
  const active = useStore($query, (query) => query.challenges)
  const labels = challengeOptions
    .filter(({ value }) => active.includes(value))
    .map(({ label }) => label)
  return (
    <SettingsDetails
      title="Challenges"
      icon={
        <Sprite
          sprite={active.length ? CHALLENGE_ON_ICON : CHALLENGE_ICON}
          scale={1}
        />
      }
      count={active.length}
      summary={labels.join(', ') || 'None'}
    >
      {groups.map(({ effect, choices }) => (
        <fieldset key={effect}>
          <legend className="text-muted-foreground text-xs font-medium">
            {effect}
          </legend>
          {choices.map(({ value, label }) => (
            <SettingSwitch
              key={value}
              label={label}
              checked={active.includes(value)}
              onChange={() => toggleChallenge(value)}
            />
          ))}
        </fieldset>
      ))}
      {active.length > 0 ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() => patchQuery({ challenges: [] })}
        >
          Clear challenges
        </Button>
      ) : null}
    </SettingsDetails>
  )
}

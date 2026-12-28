import { CaretRightIcon, CheckIcon } from '@phosphor-icons/react'
import { builtInPresets, type Preset } from '../../app/store/presets'
import { singleEffectGlow } from '../../shared/sprites/glow'
import { requirementArt } from '../../shared/sprites/requirement-art'
import { ItemSprite } from '../../shared/ui/ItemSprite'

/** Preview the actual equipment, including repeated items, in query order. */
export function IncludedPresets({
  selected,
  onChoose,
  disabled,
}: {
  selected?: Preset | undefined
  onChoose: (preset: Preset) => void
  disabled?: boolean
}) {
  return (
    <ul aria-label="Included presets" className="preset-list divide-y">
      {builtInPresets.map((preset) => {
        const { name, query } = preset
        const current = selected === preset
        const Icon = current ? CheckIcon : CaretRightIcon
        return (
          <li key={name}>
            <button
              type="button"
              aria-current={current}
              disabled={disabled}
              onClick={() => onChoose(preset)}
              className="grid w-full grid-cols-[1fr_auto_auto] items-center gap-x-1 px-2 py-2 min-[380px]:gap-x-2 text-left sm:grid-cols-[1fr_auto_7rem_auto] sm:gap-x-4 sm:px-3"
            >
              <span className="font-pixel text-px-1">{name}</span>
              <span className="text-muted-foreground text-xs tabular-nums max-sm:row-start-2 sm:col-start-3 sm:row-start-1 sm:text-right sm:text-sm">
                By floor {query.maxDepth}
              </span>
              <span
                aria-hidden
                className="preset-gear col-start-2 row-start-1 flex items-center max-sm:row-span-2 min-[380px]:max-sm:-space-x-1 max-[380px]:-space-x-3 sm:gap-1"
              >
                {query.requirements.map((row) => (
                  <ItemSprite
                    key={row.key}
                    art={requirementArt(row)}
                    glow={singleEffectGlow(row.effect)}
                  />
                ))}
              </span>
              <Icon
                aria-hidden
                weight="bold"
                className="size-4 text-primary max-sm:row-span-2"
              />
            </button>
          </li>
        )
      })}
    </ul>
  )
}

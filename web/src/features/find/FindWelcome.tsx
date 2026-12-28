import { BookmarkSimpleIcon, CaretDownIcon } from '@phosphor-icons/react'
import { useStore } from '@tanstack/react-store'
import type { RefObject } from 'react'
import { $findView } from '../../app/store/find-view'
import { $userPresets, type Preset } from '../../app/store/presets'
import { $query } from '../../app/store/query'
import { requirementArt } from '../../shared/sprites/requirement-art'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import { PresetsSection } from '../advanced/PresetsSection'
import { selectedPreset } from '../advanced/presets'
import { changeEditor, openEditor } from '../advanced/store'
import { useSearchRunning } from '../search/use-search-running'
import { ResultsActions } from './results/ResultsActions'
import { kindLabel } from './simple-items'

const categories = [
  ['weapon', 'greatsword'],
  ['armor', 'plate_armor'],
  ['wand', 'wand_fireblast'],
  ['ring', 'ring_haste'],
  ['trinket', 'rat_skull'],
  ['artifact', 'chalice_of_blood'],
] as const

export function Categories() {
  return (
    <fieldset className="grid min-w-0 grid-cols-6">
      <legend className="sr-only">Browse by item category</legend>
      {categories.map(([kind, item]) => (
        <button
          key={kind}
          type="button"
          aria-haspopup="dialog"
          className="item-family group"
          onClick={() => {
            openEditor({ type: 'new', blanket: false })
            changeEditor({ type: 'set_category', value: kind })
          }}
        >
          <span className="flex motion-safe:transition-transform motion-safe:group-hover:-translate-y-0.5">
            <ItemSprite art={requirementArt({ item })} />
          </span>
          {kindLabel(kind)}
        </button>
      ))}
    </fieldset>
  )
}

/** Browse saved searches and files without occupying a permanent toolbar. */
export function SearchTools({
  panel,
  onChoose,
}: {
  panel: RefObject<HTMLDetailsElement | null>
  onChoose: (preset: Preset) => void
}) {
  const advanced = useStore($findView) === 'advanced'
  const running = useSearchRunning()
  const query = useStore($query)
  const saved = useStore($userPresets)
  const selected = advanced ? selectedPreset(query, saved) : undefined
  return (
    <details ref={panel} className="group/tools min-w-0">
      <summary className="flex min-h-11 w-fit max-w-[calc(100%-9.5rem)] flex-wrap list-none items-center gap-x-2 text-sm font-semibold hover:text-primary group-open/tools:text-primary max-[355px]:gap-x-1 sm:max-w-[calc(100%-10.75rem)]">
        <BookmarkSimpleIcon
          aria-hidden
          weight={selected ? 'fill' : 'regular'}
          className="size-5 shrink-0 max-[355px]:hidden"
        />
        <span className="whitespace-nowrap">
          {advanced ? 'Presets & files' : 'Files'}
        </span>
        <CaretDownIcon
          aria-hidden
          className="size-3.5 shrink-0 transition-transform group-open/tools:rotate-180"
        />
        {selected ? (
          <span
            className="min-w-0 truncate text-primary group-open/tools:hidden max-sm:-mt-1 max-sm:basis-full max-sm:text-xs min-[355px]:max-sm:pl-7 sm:ml-1 sm:flex-1 sm:border-l sm:pl-3"
            title={selected.name}
          >
            {selected.name}
          </span>
        ) : null}
      </summary>
      <div className="mb-1 grid min-w-0 gap-2 border-b py-2">
        {advanced ? (
          <div className="min-w-0" inert={running}>
            <PresetsSection selected={selected} onChoose={onChoose} />
          </div>
        ) : null}
        <div className="flex flex-wrap items-center justify-between gap-1">
          <span className="text-sm text-muted-foreground">
            Search & results files
          </span>
          <ResultsActions />
        </div>
      </div>
    </details>
  )
}

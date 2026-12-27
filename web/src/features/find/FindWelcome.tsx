import {
  ArrowRightIcon,
  BookmarkSimpleIcon,
  CaretDownIcon,
} from '@phosphor-icons/react'
import { useStore } from '@tanstack/react-store'
import { $findView } from '../../app/store/find-view'
import { $query, setQuery } from '../../app/store/query'
import { requirementArt } from '../../shared/sprites/requirement-art'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import { PresetsSection } from '../advanced/PresetsSection'
import { changeEditor, openEditor } from '../advanced/store'
import { useSearchRunning } from '../search/use-search-running'
import { exampleQuery, examples, isPristine } from './quick-add'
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

function Examples() {
  const pristine = useStore($query, isPristine)
  if (!pristine) return null
  return (
    <section aria-label="Example searches">
      <h3 className="font-pixel text-px-1 mb-1">Example searches</h3>
      {examples.map((example) => (
        <button
          key={example.item}
          type="button"
          onClick={() => setQuery(exampleQuery(example))}
          className="group hover:bg-accent/50 flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-sm transition-colors"
        >
          <ItemSprite art={requirementArt(example)} />
          <span className="min-w-0 flex-1 font-medium">
            {example.name}
            {example.upgrade ? (
              <span className="text-tier-1 ml-1">
                +{example.upgrade} or better
              </span>
            ) : null}
          </span>
          <span className="text-muted-foreground text-xs">
            By floor {example.depth}
          </span>
          <ArrowRightIcon
            aria-hidden
            className="text-primary size-4 shrink-0"
          />
        </button>
      ))}
    </section>
  )
}

/** Browse saved searches and files without occupying a permanent toolbar. */
export function SearchTools() {
  const advanced = useStore($findView) === 'advanced'
  const running = useSearchRunning()
  return (
    <details className="group/tools min-w-0">
      <summary className="flex min-h-11 w-fit list-none items-center gap-2 rounded-md text-sm font-medium text-muted-foreground hover:text-foreground group-open/tools:text-primary">
        <BookmarkSimpleIcon aria-hidden className="size-5 max-[355px]:hidden" />
        {advanced ? 'Presets & files' : 'Files'}
        <CaretDownIcon
          aria-hidden
          className="size-3.5 transition-transform group-open/tools:rotate-180"
        />
      </summary>
      <div className="bg-muted/60 mb-1 grid min-w-0 gap-4 rounded-xl p-3 sm:p-4">
        {advanced ? (
          <div className="grid min-w-0 gap-3" inert={running}>
            <PresetsSection />
            <Examples />
          </div>
        ) : null}
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="text-sm text-muted-foreground">
            Search or results file
          </span>
          <ResultsActions />
        </div>
      </div>
    </details>
  )
}

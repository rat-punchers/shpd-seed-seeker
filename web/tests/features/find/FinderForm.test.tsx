import { afterEach, beforeEach, expect, it } from 'bun:test'
import { TooltipProvider } from '@seed-seeker/design/ui/tooltip'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { $findView, setFindView } from '../../../src/app/store/find-view'
import { $query, setQuery } from '../../../src/app/store/query'
import { FinderForm } from '../../../src/features/find'
import { $analysis } from '../../../src/features/find/run'
import { toSimple } from '../../../src/features/find/simple'
import {
  defaultQueryState,
  fromQueryJson,
} from '../../../src/features/query/query'
import { initialCoordinatorState } from '../../../src/features/search/coordinator-state'
import { searchStore } from '../../../src/features/search/store'

let root: Root | undefined
let container: HTMLDivElement

beforeEach(() => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  searchStore.setState(() => initialCoordinatorState())
  setQuery(defaultQueryState())
  setFindView('simple')
  container = document.createElement('div')
  document.body.append(container)
  act(() => {
    root = createRoot(container)
    root.render(
      <TooltipProvider>
        <FinderForm />
      </TooltipProvider>
    )
  })
})

afterEach(() => {
  act(() => root?.unmount())
  document.body.innerHTML = ''
  searchStore.setState(() => initialCoordinatorState())
  setQuery(defaultQueryState())
  $analysis.set(undefined)
  setFindView('advanced')
  localStorage.clear()
})

const button = (name: string) =>
  [...container.querySelectorAll('button')].find(
    (element) => element.textContent?.trim() === name
  )
const findSeeds = () =>
  [
    ...container.querySelectorAll<HTMLButtonElement>('button[type="submit"]'),
  ].find((element) => element.textContent?.startsWith('Find seeds'))
const picker = (number: number) =>
  container.querySelector<HTMLButtonElement>(
    `button[data-item-index="${number - 1}"]`
  )
/** Clicks the element in the page (the picker's menu is portaled). */
function press(selector: string, text?: string) {
  const element = [...document.querySelectorAll<HTMLElement>(selector)].find(
    (candidate) => text === undefined || candidate.textContent?.trim() === text
  )
  if (!element) throw new Error(`nothing to press: ${selector} ${text ?? ''}`)
  act(() => element.click())
}

function addRing() {
  press('button[data-item-index="-1"]')
  press('[data-slot="combobox-item"]', 'Ring of Wealth')
  press('[role="dialog"] button', 'Add item')
}

it('asks for a first item and keeps Find disabled until then', () => {
  expect(container.textContent).toContain(
    'Choose an item or a preset to start.'
  )
  expect(findSeeds()?.disabled).toBe(true)
  addRing()
  expect(picker(1)?.textContent).toContain('Ring of Wealth')
  expect(container.textContent).not.toContain(
    'Choose an item or a preset to start.'
  )
})

it('stores the item and limits only on confirmation', () => {
  act(() => button('Add item')?.click())
  expect(picker(1)).toBeNull()
  press('[data-slot="combobox-item"]', 'Wand of Frost')
  press('[aria-label="At least +2"]')
  press('[aria-label="By floor 9"]')
  expect($query.get().requirements).toHaveLength(0)
  press('[role="dialog"] button', 'Add item')
  expect(toSimple($query.get())?.constraints).toEqual([
    expect.objectContaining({
      kind: 'wand',
      item: 'wand_frost',
      minUpgrade: 2,
    }),
  ])
  expect($query.get().maxDepth).toBe(9)
  expect(picker(1)?.textContent).toContain('By floor 9')
  expect(picker(1)?.textContent).toContain('At least +2')
})

it('discards a changed floor on Cancel', () => {
  addRing()
  const before = $query.get()
  press('button[data-item-index="0"]')
  press('[aria-label="By floor 9"]')
  press('[role="dialog"] button', 'Cancel')
  expect($query.get()).toBe(before)
  expect(picker(1)?.textContent).toContain('By floor 4')
})

it('explains an impossible query and blocks Find', () => {
  addRing()
  act(() =>
    $analysis.set({
      valid: true,
      impossible: true,
      probability: null,
      notes: ['Requirement 1 needs floor 17 or later, beyond its floor limit.'],
    })
  )
  const alert = container.querySelector('[role="alert"]')
  expect(alert?.textContent).toContain('Impossible query')
  expect(alert?.textContent).toContain('needs floor 17 or later')
  expect(findSeeds()?.disabled).toBe(true)
})

it('shows the match probability of a possible query', () => {
  addRing()
  act(() =>
    $analysis.set({
      valid: true,
      impossible: false,
      probability: 0.001,
      notes: [],
    })
  )
  expect(container.textContent).toContain('Match probability ≈ 1 in 1 K')
  expect(findSeeds()?.disabled).toBe(false)
})

it('shows an Advanced query as a notice that can clear it', () => {
  act(() => setQuery({ ...defaultQueryState(), requireBlacksmith: true }))
  expect(container.textContent).toContain('Advanced query active')
  expect(picker(1)).toBeNull()
  act(() => button('Clear')?.click())
  expect($query.get()).toEqual(defaultQueryState())
})

it('opens an Advanced query in the Advanced view, which shows all of it', () => {
  act(() =>
    setQuery(
      fromQueryJson(
        '{"requirements":[{"kind":"weapon","effect":"Blazing"}],"auto_apply_trinket":true}'
      )
    )
  )
  expect(container.textContent).toContain('Advanced query active')
  act(() => button('Edit in Advanced')?.click())
  expect($findView.get()).toBe('advanced')
  expect(container.textContent).not.toContain('Advanced query active')
  expect(container.querySelector('[data-slot="chip-name"]')?.textContent).toBe(
    'Any weapon'
  )
  expect(container.textContent).toContain('1 requirement')
  // Find stays, and the match rule is Simple's alone.
  expect(findSeeds()).toBeDefined()
  expect(container.querySelector('#finder-match-rule')).toBeNull()
})

it('locks the rows and offers Pause while a search runs', () => {
  addRing()
  act(() => searchStore.setState((state) => ({ ...state, state: 'running' })))
  expect(button('Pause search')).toBeDefined()
  expect(findSeeds()).toBeUndefined()
  expect(picker(1)?.disabled).toBe(true)
  expect(button('Add item')?.disabled).toBe(true)
  act(() => searchStore.setState((state) => ({ ...state, state: 'stopping' })))
  expect(button('Pausing…')?.disabled).toBe(true)
})

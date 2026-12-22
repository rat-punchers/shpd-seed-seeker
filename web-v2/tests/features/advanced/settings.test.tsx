import { afterEach, beforeEach, expect, it } from 'bun:test'
import { TooltipProvider } from '@seed-seeker/design/ui/tooltip'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import {
  $query,
  $workerCount,
  setQuery,
  setWorkerCount,
} from '../../../src/app/store/query'
import { AdvancedQuery } from '../../../src/features/advanced'
import { challengeEffect } from '../../../src/features/advanced/settings/Challenges'
import {
  defaultQueryState,
  fromQueryJson,
} from '../../../src/features/query/query'

let root: Root | undefined
let container: HTMLDivElement
const cores = Object.getOwnPropertyDescriptor(
  Navigator.prototype,
  'hardwareConcurrency'
)

function stubCores(count: number) {
  Object.defineProperty(navigator, 'hardwareConcurrency', {
    configurable: true,
    get: () => count,
  })
}

async function render(document?: string) {
  setQuery(document ? fromQueryJson(document) : defaultQueryState())
  container = window.document.createElement('div')
  window.document.body.append(container)
  await act(async () => {
    root = createRoot(container)
    root.render(
      <TooltipProvider>
        <AdvancedQuery />
      </TooltipProvider>
    )
  })
}

beforeEach(() => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  stubCores(8)
})

afterEach(() => {
  act(() => root?.unmount())
  root = undefined
  document.body.innerHTML = ''
  setQuery(defaultQueryState())
  // The instance property shadows the prototype's getter; drop it.
  Reflect.deleteProperty(navigator, 'hardwareConcurrency')
  if (cores)
    Object.defineProperty(Navigator.prototype, 'hardwareConcurrency', cores)
  localStorage.clear()
})

const section = (name: string) =>
  container.querySelector<HTMLElement>(`section[aria-label="${name}"]`)
const summaryText = (name: string) =>
  section(name)?.querySelector('[data-slot="collapsible-trigger"]')?.textContent
const scope = () =>
  container.querySelector<HTMLElement>(
    'section[aria-labelledby="search-scope-heading"]'
  )
const control = (label: string) => {
  const element = [...container.querySelectorAll('label')].find(
    (candidate) => candidate.textContent?.trim() === label
  )
  return window.document.getElementById(element?.htmlFor ?? '')
}
const buttonNamed = (name: string) =>
  [...container.querySelectorAll('button')].find(
    (element) => element.textContent?.trim() === name
  )
const click = (element: Element | null | undefined) =>
  act(async () => (element as HTMLElement | undefined)?.click())

/** Moves a slider's thumb to option `index` from the keyboard, one key at a time. */
async function slide(thumb: HTMLElement, index: number) {
  const key = (name: string) =>
    act(async () => {
      thumb.dispatchEvent(
        new KeyboardEvent('keydown', { key: name, bubbles: true })
      )
    })
  await key('Home')
  for (let step = 0; step < index; step++) await key('ArrowRight')
}

it('keeps the floor limit visible and folds the other settings into More options', async () => {
  await render()
  const settings = scope()
  const details = settings?.querySelector('details')
  expect(details?.open).toBe(false)
  expect(details?.querySelector('summary')?.textContent).toContain(
    'More options'
  )
  expect(details?.querySelector('[aria-label="Floor limit"]')).toBeNull()
  const titles = [...(details?.querySelectorAll('section[aria-label]') ?? [])]
    .filter((el) => el.parentElement === details?.lastElementChild)
    .map((el) => el.getAttribute('aria-label'))
  expect(titles).toEqual([
    'Blanket Requirements',
    'Wandmaker',
    'Blacksmith',
    'Rooms and feelings',
    'Performance',
    'Challenges',
  ])
  for (const name of titles)
    expect(
      section(name as string)
        ?.querySelector('[data-slot="collapsible"]')
        ?.getAttribute('data-state')
    ).toBe('closed')
  // The Requirements board holds no setting.
  expect(
    section('Requirements')?.querySelector('[data-farming-floors]')
  ).toBeNull()
})

it('moves the floor limit across the selector floors only', async () => {
  await render()
  const slider = scope()?.querySelector<HTMLElement>(
    '[role="slider"]'
  ) as HTMLElement
  expect(slider.getAttribute('aria-label')).toBe('Floor limit')
  expect(scope()?.textContent).toContain('Floors 1–24')
  // Option 4 is floor 6: the empty boss floor 5 is not offered.
  await slide(slider, 4)
  expect($query.get().maxDepth).toBe(6)
  expect(scope()?.textContent).toContain('Floors 1–6')
  await slide(slider, 0)
  expect(scope()?.textContent).toContain('Floor 1')
})

it('shows AutoTrinket on and defers only to an explicit trinket selection', async () => {
  await render()
  const autoTrinket = () => control('AutoTrinket')
  expect(autoTrinket()?.getAttribute('aria-checked')).toBe('true')
  await click(autoTrinket())
  expect($query.get().autoApplyTrinket).toBe(false)
  await click(autoTrinket())
  expect($query.get().autoApplyTrinket).toBe(true)
  await act(async () =>
    setQuery(
      fromQueryJson(
        '{"auto_apply_trinket":true,"requirements":[{"any_of":[{"item":"rat_skull"},{"item":"mimic_tooth"}]}]}'
      )
    )
  )
  expect(autoTrinket()?.hasAttribute('disabled')).toBe(false)
  await act(async () =>
    setQuery(
      fromQueryJson(
        '{"auto_apply_trinket":true,"requirements":[{"item":"rat_skull","select_trinket":true}]}'
      )
    )
  )
  expect(autoTrinket()?.hasAttribute('disabled')).toBe(true)
  expect(autoTrinket()?.getAttribute('aria-checked')).toBe('true')
  expect(scope()?.textContent).toContain(
    'Uses your explicit trinket selection instead.'
  )
})

it('picks the Wandmaker quest and counts it', async () => {
  await render()
  const trigger =
    section('Wandmaker')?.querySelector<HTMLElement>('[role="combobox"]')
  const options = () => [
    ...document.querySelectorAll<HTMLElement>('[role="option"]'),
  ]
  const open = () =>
    act(async () => {
      trigger?.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })
      )
    })
  const pick = (label: string) =>
    click(options().find((option) => option.textContent === label))
  await open()
  expect(options().map((option) => option.textContent)).toEqual([
    'Any',
    'Corpse Dust',
    'Elemental Embers',
    'Rotberry',
  ])
  await pick('Rotberry')
  expect($query.get().wandmakerQuest).toBe('rotberry')
  expect(summaryText('Wandmaker')).toBe('Wandmaker1')
  await open()
  await pick('Any')
  expect($query.get().wandmakerQuest).toBeUndefined()
})

it('requires the Blacksmith only below his last floor, and excludes his rewards', async () => {
  await render('{"max_depth":24,"requirements":[]}')
  expect(
    control('Require accessible blacksmith')?.hasAttribute('disabled')
  ).toBe(true)
  await act(async () => setQuery({ ...$query.get(), maxDepth: 9 }))
  await click(control('Require accessible blacksmith'))
  await click(control('Exclude Smith rewards'))
  expect($query.get()).toMatchObject({
    requireBlacksmith: true,
    excludeBlacksmithRewards: true,
  })
  expect(summaryText('Blacksmith')).toBe('Blacksmith2')
})

it('toggles the three farming floors, and lists and removes other floor requirements', async () => {
  await render(
    '{"max_depth":9,"floor_requirements":[{"depth":3,"feeling":"water","rooms":["shop"]}],"requirements":[]}'
  )
  const farming = section('Rooms and feelings')?.querySelector(
    '[data-farming-floors]'
  )
  expect(farming?.querySelector('legend')?.textContent).toContain(
    'Ring of Wealth farming floors'
  )
  expect(
    farming?.querySelector('[aria-label="About Ring of Wealth farming floors"]')
      ?.tagName
  ).toBe('BUTTON')
  const floor17 = () => buttonNamed('Floor 17')
  expect(
    [...(farming?.querySelectorAll('[data-slot="toggle"]') ?? [])].map(
      (element) => element.textContent
    )
  ).toEqual(['Floor 7', 'Floor 17', 'Floor 22'])
  await click(floor17())
  expect(floor17()?.getAttribute('aria-pressed')).toBe('true')
  expect($query.get().floorRequirements).toEqual([
    { depth: 3, feeling: 'water', rooms: ['shop'] },
    { depth: 17, feeling: 'dark', any_rooms: ['garden', 'secret_garden'] },
  ])
  // A farming floor past the floor limit raises it.
  expect($query.get().maxDepth).toBe(17)
  expect(summaryText('Rooms and feelings')).toBe('Rooms and feelings2')
  const other = container.querySelector('[data-floor-requirement="3"]')
  expect(other?.textContent).toContain('water floor')
  expect(other?.textContent).toContain('shop')
  expect(container.querySelector('[data-floor-requirement="17"]')).toBeNull()
  await click(floor17())
  await click(
    container.querySelector('[aria-label="Remove floor 3 requirement"]')
  )
  expect($query.get().floorRequirements).toEqual([])
})

it('sets the worker count, and has no Workers slider on one core', async () => {
  setWorkerCount(8)
  await render()
  const workers = section('Performance')?.querySelector<HTMLElement>(
    '[role="slider"]'
  ) as HTMLElement
  expect(section('Performance')?.textContent).toContain('8 of 8 cores')
  await slide(workers, 2)
  expect($workerCount.get()).toBe(3)
  expect(section('Performance')?.textContent).toContain('3 of 8 cores')
  act(() => root?.unmount())
  setWorkerCount(8)
  stubCores(1)
  await render()
  // The section stays for the GPU setting.
  expect(control('GPU acceleration')).not.toBeNull()
  expect(section('Performance')?.querySelector('[role="slider"]')).toBeNull()
  expect(container.textContent).not.toContain('Workers')
})

it('toggles challenges and says what each changes', async () => {
  await render()
  await click(control('Barren Land'))
  await click(control('Badder Bosses'))
  expect($query.get().challenges).toEqual(['barren_land', 'badder_bosses'])
  expect(summaryText('Challenges')).toBe('Challenges2')
  await click(control('Barren Land'))
  expect($query.get().challenges).toEqual(['badder_bosses'])
  expect(challengeEffect('badder_bosses')).toBe('Changes boss layouts.')
  expect(challengeEffect('into_darkness')).toBe('Changes level generation.')
  expect(challengeEffect('on_diet')).toBe('No effect on seed content.')
  expect(section('Challenges')?.textContent).toContain(
    'No effect on seed content.'
  )
})

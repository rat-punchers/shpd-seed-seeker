import { expect, it } from 'bun:test'
import { act } from 'react'
import { pickerFilter } from '../../../src/features/advanced/sheet/picker-filter'
import {
  click,
  installBoardHarness,
  press,
  render,
  requirements,
} from './board-harness'

installBoardHarness()

const sheet = () =>
  document.querySelector<HTMLElement>('[data-slot="requirement-sheet"]')

function control(selector: string): HTMLElement {
  const node = sheet()?.querySelector<HTMLElement>(selector)
  if (!node) throw new Error(`Missing editor control ${selector}`)
  return node
}

async function commit(target: HTMLElement, modifier: 'ctrlKey' | 'metaKey') {
  const event = new KeyboardEvent('keydown', {
    key: 'Enter',
    [modifier]: true,
    cancelable: true,
    bubbles: true,
  })
  await act(async () => {
    target.dispatchEvent(event)
  })
  return event
}

it('matches headings, tier, names and punctuation in the active family', () => {
  const wand = { label: 'Wand of Frost', value: 'wand_frost' }
  const artifact = {
    label: "Timekeeper's Hourglass",
    value: 'timekeepers_hourglass',
  }
  const sword = { label: 'Sword', value: 'sword' }
  const match = pickerFilter([
    { value: 'Wands', items: [wand] },
    { value: 'Artifacts', items: [artifact] },
  ])
  const weapon = pickerFilter([{ value: 'Tier 3', items: [sword] }], 'Weapons')
  expect(weapon(sword, 'tier 3 weapon')).toBe(true)
  expect(weapon(sword, 'tier 2')).toBe(false)
  expect(match(wand, ' FrO  wand  ')).toBe(true)
  expect(match(wand, 'wand of fro')).toBe(true)
  expect(match(wand, 'Frost ring')).toBe(false)
  expect(match(artifact, 'timekeepers')).toBe(true)
  expect(match(artifact, 'timekeeper’s')).toBe(true)
  expect(match(artifact, 'timekeepers_hour')).toBe(true)
  expect(match(artifact, ' ')).toBe(true)
})

it('opens a picker from the keyboard, shows live draft details and saves only on commit', async () => {
  await render('{"requirements":[]}')
  await click('Add requirement')
  const effects = control('[aria-label="Enchantment"]')
  await press(effects, 'ArrowDown')
  const entry = [
    ...document.querySelectorAll<HTMLElement>('[data-slot="combobox-item"]'),
  ].find((node) => node.textContent?.trim() === 'Blazing')
  if (!entry) throw new Error('Missing Blazing enchantment')
  await act(async () => entry.click())
  await click('Done')
  await click('One more', control('[aria-label="Total item count"]'))
  const summary = control('[data-slot="dialog-description"]')
  expect(summary.textContent).toContain('Blazing')
  expect(summary.textContent).toContain('×2')
  expect(requirements()).toEqual([])
  const event = await commit(effects, 'ctrlKey')
  expect(event.defaultPrevented).toBe(true)
  expect(sheet()).toBeNull()
  expect(requirements()).toHaveLength(2)
  expect(requirements()[0]).toMatchObject({ kind: 'weapon', effect: 'Blazing' })
})

it('keeps invalid drafts open when the save shortcut is used', async () => {
  await render('{"requirements":[{"item":"rat_skull"}]}')
  await click('Add requirement')
  await click('Trinket', control('[aria-label="Category"]'))
  const item = control('[aria-label="Item"]')
  expect(item.textContent).toBe('Rat Skull')
  await commit(item, 'metaKey')
  expect(control('[role="alert"]').textContent).toContain('already required')
  expect(requirements()).toHaveLength(1)
  await click('Cancel', sheet() ?? document)
})

it('keeps the first typed character and lets the player clear the filter', async () => {
  await render('{"requirements":[]}')
  await click('Add requirement')
  const item = control('[aria-label="Item"]')
  await press(item, 's')
  const search = document.querySelector<HTMLInputElement>(
    'input[aria-label="Search item"]'
  )
  expect(search?.value).toBe('s')
  await click('Clear filter')
  expect(search?.value).toBe('')
  expect(document.activeElement).toBe(search)
})

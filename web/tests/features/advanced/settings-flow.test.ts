import { expect, it } from 'bun:test'
import { act } from 'react'
import { $query } from '../../../src/app/store/query'
import {
  availableFloors,
  saveFloorRequirement,
} from '../../../src/features/advanced/settings/edit'
import { toQueryDocument } from '../../../src/features/query/query'
import { button, click, installBoardHarness, render } from './board-harness'

installBoardHarness()

function disclosure(section: string) {
  const trigger = document.querySelector<HTMLButtonElement>(
    `section[aria-label="${section}"] [data-slot="collapsible-trigger"]`
  )
  if (!trigger) throw new Error(`Missing settings disclosure for ${section}`)
  return trigger
}

function summary(section: string) {
  const id = disclosure(section).getAttribute('aria-describedby')
  return id ? document.getElementById(id)?.textContent : null
}

function floorControl(name: 'depth' | 'feeling') {
  const node = document.querySelector<HTMLSelectElement>(
    `[role="dialog"] select[id$="-${name}"]`
  )
  if (!node) throw new Error(`Missing ${name} selector`)
  return node
}

async function select(name: 'depth' | 'feeling', value: string) {
  const node = floorControl(name)
  await act(async () => {
    node.value = value
    node.dispatchEvent(new Event('change', { bubbles: true }))
  })
}

async function pickRoom(label: string) {
  const room = [
    ...document.querySelectorAll<HTMLElement>('[data-slot="combobox-item"]'),
  ].find((item) => item.textContent?.trim() === label)
  if (!room) throw new Error(`Room not found: ${label}`)
  await act(async () => room.click())
}

it('jumps to each region’s last searchable floor and updates collapsed values', async () => {
  await render(
    '{"requirements":[],"wandmaker_quest":"corpse_dust","challenges":["on_diet","barren_land"]}'
  )
  expect(summary('Challenges')).toBe('On Diet, Barren Land')
  expect(summary('Wandmaker')).toBe('Corpse Dust')
  for (const [depth, region] of [
    [4, 'Sewers'],
    [9, 'Prison'],
    [14, 'Caves'],
    [20, 'City'],
    [24, 'Halls'],
  ] as const) {
    const label = `Limit to floor ${depth} ${region}`
    await click(label)
    expect(button(label)?.getAttribute('aria-pressed')).toBe('true')
    expect($query.get().maxDepth).toBe(depth)
    expect(summary('Blacksmith')).toBe(depth < 14 ? 'Optional' : 'Guaranteed')
  }
  await act(async () => disclosure('Challenges').click())
  await click('Clear challenges')
  expect(summary('Challenges')).toBe('None')
  expect($query.get().challenges).toEqual([])
})

it('adds, revises and removes one regular floor with both kinds of room choices', async () => {
  await render('{"requirements":[],"max_depth":4}')
  await click('Rooms and feelings')
  await click('Add floor filter')
  expect(button('Add filter')?.disabled).toBe(true)
  expect(floorControl('depth').options.length).toBe(20)
  await select('depth', '17')
  await select('feeling', 'dark')
  await click('All of these rooms')
  await pickRoom('Garden')
  await click('Done')
  await click('At least one of these rooms')
  await pickRoom('Secret library')
  await pickRoom('Library')
  await click('Done')
  expect($query.get().floorRequirements).toBeUndefined()
  await click('Add filter')
  expect(toQueryDocument($query.get())).toMatchObject({
    max_depth: 17,
    floor_requirements: [
      {
        depth: 17,
        feeling: 'dark',
        rooms: ['garden'],
        any_rooms: ['secret_library', 'library'],
      },
    ],
  })
  expect(summary('Rooms and feelings')).toBe('Floor 17')
  await click('Limit to floor 9 Prison')
  await click('Raise limit to required floor 17')
  expect($query.get().maxDepth).toBe(17)
  // The farming shortcut would otherwise overwrite the custom filter.
  expect(button('Floor 17')?.disabled).toBe(true)
  const edit = document.querySelector<HTMLButtonElement>(
    '[aria-label^="Edit floor 17 filter"]'
  )
  await act(async () => edit?.click())
  await select('depth', '16')
  await click('Remove garden from all of these rooms')
  await click('Save changes')
  expect(button('Floor 17')?.disabled).toBe(false)
  expect($query.get().floorRequirements).toEqual([
    { depth: 16, feeling: 'dark', any_rooms: ['secret_library', 'library'] },
  ])
  await click('Remove floor 16 requirement')
  expect(summary('Rooms and feelings')).toBe('No filters')
})

it('keeps drafts private, distinguishes Normal from Any and blocks invalid first floors', async () => {
  await render('{"requirements":[]}')
  await click('Rooms and feelings')
  await click('Add floor filter')
  await select('depth', '1')
  await select('feeling', 'dark')
  expect(button('Add filter')?.disabled).toBe(true)
  await click('Cancel')
  expect($query.get().floorRequirements).toBeUndefined()
  await click('Add floor filter')
  expect(floorControl('feeling').value).toBe('')
  await select('depth', '1')
  await select('feeling', 'none')
  await click('Add filter')
  expect($query.get().floorRequirements).toEqual([
    { depth: 1, feeling: 'none' },
  ])
  expect(
    document.querySelector('[data-floor-requirement="1"]')?.textContent
  ).toContain('normal floor')
})

it('never overwrites another filter or adds a duplicated, empty or boss floor', () => {
  expect(saveFloorRequirement({ depth: 12, feeling: 'grass' })).toBe(true)
  const before = $query.get()
  expect(availableFloors(before.floorRequirements ?? [])).not.toContain(12)
  expect(availableFloors(before.floorRequirements ?? [], 12)).toContain(12)
  expect(saveFloorRequirement({ depth: 12, feeling: 'grass' })).toBe(false)
  expect(saveFloorRequirement({ depth: 20, rooms: ['shop'] })).toBe(false)
  expect(saveFloorRequirement({ depth: 9 })).toBe(false)
  expect($query.get()).toBe(before)
})

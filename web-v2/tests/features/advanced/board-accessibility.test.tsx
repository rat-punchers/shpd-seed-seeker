import { expect, it } from 'bun:test'
import { act } from 'react'
import { scrollDrag } from '../../../src/features/advanced/board/drag-scroll'
import {
  button,
  chip,
  click,
  DISINTEGRATION,
  FROST,
  ghost,
  installBoardHarness,
  press,
  render,
  requirements,
} from './board-harness'

installBoardHarness()

function expectFocus(target: HTMLElement | undefined) {
  if (!target) throw new Error('Missing focus target')
  const describe = (element: Element | null) =>
    element?.getAttribute('aria-label') ??
    element?.textContent?.trim().slice(0, 40)
  expect(
    document.activeElement === target,
    `Expected focus on ${describe(target)}, got ${describe(document.activeElement)}`
  ).toBe(true)
}

function editButton(name: string) {
  const trigger = chip(name).querySelector<HTMLButtonElement>(
    'button[data-slot="chip"]'
  )
  if (!trigger) throw new Error(`No edit button for ${name}`)
  return trigger
}

it('exposes the item actions without a right click and restores keyboard focus', async () => {
  await render(JSON.stringify({ requirements: [FROST, DISINTEGRATION] }))
  const actions = button('Actions for Wand of Frost')
  if (!actions) throw new Error('Missing menu trigger')
  expect(actions.getAttribute('aria-expanded')).toBe('false')
  await act(async () => actions.click())
  expect(actions.getAttribute('aria-expanded')).toBe('true')
  expectFocus(button('Edit…'))
  await press(document.activeElement as HTMLElement, 'ArrowUp')
  expectFocus(button('Remove'))
  await press(document.activeElement as HTMLElement, 'Home')
  expectFocus(button('Edit…'))
  await press(document.activeElement as HTMLElement, 'ArrowDown')
  expectFocus(button('orEither/or with…'))
  await press(document.activeElement as HTMLElement, 'Escape')
  expect(document.querySelector('[role="menu"]')).toBeNull()
  expectFocus(actions)
  expect(actions.getAttribute('aria-expanded')).toBe('false')
})

it('selects an alternative with native buttons and offers an explicit cancel', async () => {
  await render(JSON.stringify({ requirements: [FROST, DISINTEGRATION] }))
  const pick = async () => {
    await click('Actions for Wand of Frost')
    await click('orEither/or with…')
  }
  await pick()
  expectFocus(editButton('Wand of Disintegration'))
  await click('Cancel either/or')
  expect(requirements()).toEqual([FROST, DISINTEGRATION])
  await pick()
  await act(async () => editButton('Wand of Disintegration').click())
  expect(requirements()).toEqual([{ any_of: [DISINTEGRATION, FROST] }])
  expect(document.querySelector('[role="dialog"]')).toBeNull()
})

it('separates the item button from badge controls and their keystrokes', async () => {
  await render(JSON.stringify({ requirements: [FROST, FROST] }))
  const edit = editButton('Wand of Frost')
  expect(edit.querySelector('button')).toBeNull()
  await click('×2')
  const fewer = button('One fewer')
  if (!fewer) throw new Error('Missing stepper')
  expectFocus(fewer)
  await press(fewer, 'Enter')
  await press(fewer, 'Delete')
  expect(document.querySelector('[role="dialog"]')).toBeNull()
  expect(requirements()).toEqual([FROST, FROST])
  await press(fewer, 'Escape')
  expect(button('×2')).toBeDefined()
  await act(async () => edit.click())
  expect(
    document.querySelector('[data-slot="requirement-sheet"]')
  ).not.toBeNull()
})

it('moves focus to the next item and then Add on keyboard removal', async () => {
  await render(JSON.stringify({ requirements: [FROST, DISINTEGRATION] }))
  await press(editButton('Wand of Frost'), 'Delete')
  expectFocus(editButton('Wand of Disintegration'))
  await press(editButton('Wand of Disintegration'), 'Backspace')
  expectFocus(button('Add requirement'))
})

it('leaves touch scrolling on the name and drags only from the grip', async () => {
  await render(JSON.stringify({ requirements: [FROST, DISINTEGRATION] }))
  const source = editButton('Wand of Frost')
  source.setPointerCapture = () => {}
  const grip = source.querySelector<HTMLElement>('[data-drag-handle]')
  if (!grip) throw new Error('Missing drag grip')
  document.elementFromPoint = () => chip('Wand of Disintegration')
  const touch = (target: Element, type: string, y: number) =>
    act(async () => {
      target.dispatchEvent(
        new PointerEvent(type, {
          bubbles: true,
          pointerType: 'touch',
          pointerId: 5,
          button: 0,
          clientY: y,
        })
      )
    })
  await touch(source, 'pointerdown', 20)
  await touch(source, 'pointermove', 60)
  expect(ghost()).toBeNull()
  await touch(source, 'pointerup', 60)
  expect(requirements()).toEqual([FROST, DISINTEGRATION])
  await touch(grip, 'pointerdown', 20)
  await touch(source, 'pointermove', 60)
  expect(ghost()).not.toBeNull()
  await touch(source, 'pointerup', 60)
  expect(requirements()).toEqual([{ any_of: [DISINTEGRATION, FROST] }])
})

it('scrolls to reach a drop target and stops at the end of the board', () => {
  const sidebar = document.createElement('div')
  const rows = document.createElement('div')
  sidebar.style.overflowY = 'auto'
  Object.defineProperties(sidebar, {
    scrollHeight: { value: 600 },
    clientHeight: { value: 200 },
  })
  sidebar.getBoundingClientRect = () => new DOMRect(0, 50, 288, 200)
  rows.getBoundingClientRect = () =>
    new DOMRect(0, 50 - sidebar.scrollTop, 288, 260)
  sidebar.append(rows)
  document.body.append(sidebar)

  expect(scrollDrag(rows, 144, 150)).toBe(false)
  expect(scrollDrag(rows, 144, 245)).toBe(true)
  expect(sidebar.scrollTop).toBeGreaterThan(0)
  sidebar.scrollTop = 60
  expect(scrollDrag(rows, 144, 245)).toBe(false)
  expect(sidebar.scrollTop).toBe(60)
  expect(scrollDrag(rows, 144, 55)).toBe(true)
  expect(sidebar.scrollTop).toBeLessThan(60)
})

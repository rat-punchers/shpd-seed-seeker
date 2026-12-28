import { afterEach, describe, expect, it } from 'bun:test'
import { TooltipProvider } from '@seed-seeker/design/ui/tooltip'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import type { SeedReport } from '../../../src/engine/types'
import { itemGlow } from '../../../src/features/analyze/report/item-glow'
import { SeedReportView } from '../../../src/features/analyze/report/SeedReportView'
import { realReport } from './fixtures'

let root: Root | undefined
let container: HTMLDivElement

function render(report: SeedReport) {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  container = document.createElement('div')
  document.body.append(container)
  act(() => {
    root = createRoot(container)
    root.render(
      <TooltipProvider>
        <SeedReportView
          report={report}
          trinketChoice={{ busy: false, select: () => {} }}
        />
      </TooltipProvider>
    )
  })
}

afterEach(() => {
  act(() => root?.unmount())
  document.body.innerHTML = ''
})

const glyphsIn = (element: Element | null | undefined) =>
  [...(element?.querySelectorAll<HTMLElement>('span') ?? [])].filter((span) =>
    span.style.backgroundImage.includes('item_icons.png')
  )

describe('game art in the report', () => {
  it('uses game colors and periods only for actual effects', () => {
    expect(itemGlow(null)).toBeNull()
    expect(itemGlow({ name: 'Blazing', kind: 'enchantment' })).toEqual({
      color: '#ff4400',
      period: 1,
    })
    expect(itemGlow({ name: 'Potential', kind: 'enchantment' })).toEqual({
      color: '#ffffff',
      period: 0.6,
    })
    expect(itemGlow({ name: 'Annoying', kind: 'curse' })).toEqual({
      color: '#000000',
      period: 1,
    })
    expect(itemGlow({ name: 'Unknown', kind: 'enchantment' })).toBeUndefined()
  })

  it('shows the Ghost quest target as its mob instead of text', async () => {
    const report = await realReport('aaa-aaa-aaa.json')
    render(report)
    const ghost = report.quests.find((quest) => quest.quest === 'ghost')
    const target = container.querySelector(
      `[data-quest="ghost"] [data-quest-target="${ghost?.variant}"]`
    )
    expect(target?.querySelector('[role="img"]')).not.toBeNull()
    expect(target?.textContent).toBe('')
  })

  it('draws a glyph over every identified appearance', async () => {
    render(await realReport('aaa-aaa-aaa.json'))
    expect(glyphsIn(container.querySelector('[data-identities]'))).toHaveLength(
      36
    )
  })

  it('uses the same appearance in each caption and accessible name', async () => {
    const report = await realReport('aaa-aaa-aaa.json')
    render(report)
    const { potions, scrolls, rings } = report.identities
    const slots = [...container.querySelectorAll('[data-slot="identity-box"]')]
    expect(
      slots.map((button) => [
        button.textContent,
        button.getAttribute('aria-label'),
      ])
    ).toEqual(
      [...potions, ...scrolls, ...rings].map(({ appearance, name }) => [
        appearance,
        `${appearance} · ${name}`,
      ])
    )
  })

  it('draws a glyph over every listed potion and scroll', async () => {
    const report = await realReport('aaa-aaa-aaa.json')
    render(report)
    const slots = [
      ...container.querySelectorAll('[data-slot="item-box"]'),
    ].filter((slot) =>
      /^(\d+ × )?((Potion|Scroll) of|Exotic)/.test(
        slot.getAttribute('aria-label') ?? ''
      )
    )
    expect(slots.length).toBeGreaterThan(0)
    for (const slot of slots) {
      const label = slot.getAttribute('aria-label')
      expect([label, glyphsIn(slot).length]).toEqual([label, 1])
    }
  })

  it('backs cursed gear without obscuring upgrades or changing its accessible name', async () => {
    render(await realReport('aaa-aaa-aaa.json'))
    const cursed = container.querySelectorAll(
      '[data-slot="item-box"][data-cursed]'
    )
    expect(cursed.length).toBeGreaterThan(0)
    for (const slot of cursed) {
      expect(slot.getAttribute('aria-label')).toContain(', cursed')
    }
    expect(
      container.querySelector('[data-cursed] [data-upgrade="+1"]')
    ).not.toBeNull()
    expect(
      container.querySelector(
        '[data-slot="item-box"]:not([data-cursed])[aria-label*=", cursed"]'
      )
    ).toBeNull()
  })

  it('draws the alchemy pot from the game tiles', async () => {
    render(await realReport('aaa-aaa-aaa.json'))
    const pot = container.querySelector<HTMLElement>(
      '[data-alchemy-pot] span[aria-hidden]'
    )
    expect(pot?.style.backgroundImage).toContain('alchemy_pots')
  })
})

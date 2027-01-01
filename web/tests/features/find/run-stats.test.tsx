import { expect, it } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import {
  $contributions,
  LOCAL,
} from '../../../src/features/environments/controller'
import { RunStats } from '../../../src/features/find/results/RunStats'
import { initialCoordinatorState } from '../../../src/features/search/coordinator-state'

it('splits only contributing peers from the current run, including remote-only scans', () => {
  const previous = $contributions.state
  const peer = { tested: 100, matches: 0, active: true, rate: 3500 }
  const render = (sessionId: number, rate: number) =>
    renderToStaticMarkup(
      <RunStats
        search={{
          ...initialCoordinatorState(),
          sessionId,
          state: 'running',
          rate,
        }}
      />
    )
  try {
    $contributions.set({
      sessionId: 7,
      waiting: false,
      byId: {
        [LOCAL]: { ...peer, rate: 1000 },
        phone: peer,
        laptop: peer,
        idle: { ...peer, active: false },
        waiting: { ...peer, rate: 0 },
      },
    })
    expect(render(7, 8000)).toContain('This device 1K/s · Community 7K/s')
    expect(render(7, 8000)).toContain('2 helpers')
    expect(render(8, 1000)).not.toContain('helpers')
    $contributions.set({ sessionId: 7, waiting: false, byId: { phone: peer } })
    expect(render(7, 3500)).toContain('This device 0/s · Community 3.5K/s')
  } finally {
    $contributions.set(previous)
  }
})

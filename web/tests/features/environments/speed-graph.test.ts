import { expect, it } from 'bun:test'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { SpeedGraph } from '../../../src/features/environments/SpeedGraph'

it('draws the past hour as one line that rests at zero between searches', () => {
  const draw = (minutes: number[], active: boolean) => {
    const graph = renderToStaticMarkup(
      createElement(SpeedGraph, {
        history: minutes.map((minute) => ({ at: minute * 60_000, rate: 10 })),
        now: 60 * 60_000,
        active,
      })
    )
    // The grid, the area and a single line.
    expect(graph.match(/<path/g)).toHaveLength(3)
    return graph.match(/d="(M[^"VH]+)"/)?.[1]
  }
  // An isolated report, then a search whose reports are up to four minutes apart.
  expect(draw([10, 30, 33, 37], false)).toBe(
    'M0 84L45 84L50 4L55 84L145 84L150 4L165 4L185 4L190 84L300 84'
  )
  // Reports near either edge of the hour reach it while a search is running.
  expect(draw([1, 3], false)).toBe('M0 4L5 4L15 4L20 84L300 84')
  expect(draw([56], true)).toBe('M0 84L275 84L280 4L300 4')
  expect(draw([58], false)).toBe('M0 84L285 84L290 4L295 84L300 84')
})

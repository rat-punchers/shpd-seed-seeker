import { expect, test } from 'bun:test'
import { appConfig, CONFIG, configScript } from '../../src/config'

test('preview links and pre-paint storage stay within the PR', () => {
  const base = '/shpd-seed-seeker/pr-229/'
  const preview = appConfig(base)
  expect(preview.routes).toEqual({
    home: base,
    analyze: `${base}analyze`,
    find: `${base}find`,
    advanced: `${base}find/advanced`,
    community: `${base}community`,
    settings: `${base}settings`,
  })
  expect(preview.links.license).toBe(`${base}licenses/COPYING.txt`)
  expect(preview.links.attribution.startsWith(base)).toBe(true)
  expect(preview.storageKeys.theme).not.toBe(CONFIG.storageKeys.theme)
  expect(preview.storageKeys.theme).not.toBe(
    appConfig('/pr-230/').storageKeys.theme
  )
  expect(configScript(preview)).toContain(preview.storageKeys.theme)
})

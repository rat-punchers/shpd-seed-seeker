import { test as base } from '@playwright/test'
import { stubGitHubStars } from './github-stars'

/**
 * Project Playwright fixture: stubs the GitHub repository API on every context
 * so the suite runs deterministically without hitting live rate limits.
 * Individual tests can override the route via `page.route(...)`.
 */
export const test = base.extend({
  context: async ({ context }, use) => {
    await stubGitHubStars(context)
    await use(context)
  },
})

export {
  expect,
  type JSHandle,
  type Locator,
  type Page,
} from '@playwright/test'

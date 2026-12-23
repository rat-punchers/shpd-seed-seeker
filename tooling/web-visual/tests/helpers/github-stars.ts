import type { BrowserContext, Page } from '@playwright/test'

export const GITHUB_REPO_API =
  'https://api.github.com/repos/rat-punchers/shpd-seed-seeker'

/**
 * Intercepts the GitHub repository API so browser tests stay offline-safe and
 * never hit GitHub's unauthenticated rate limit.
 */
export async function stubGitHubStars(
  target: BrowserContext | Page,
  stars: number | null = 20
): Promise<void> {
  await target.route(GITHUB_REPO_API, (route) =>
    route.fulfill({
      status: stars === null ? 503 : 200,
      contentType: 'application/json',
      body: JSON.stringify(
        stars === null
          ? { message: 'stubbed error' }
          : { stargazers_count: stars }
      ),
    })
  )
}

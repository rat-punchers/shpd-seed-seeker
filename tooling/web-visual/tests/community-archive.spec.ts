import { communityFixture } from './helpers/community'
import { expect, test } from './helpers/test'

test('loads older finds, keeps them through refresh and blocks stale replays after a game patch', async ({
  page,
}) => {
  const fixture = communityFixture()
  const [latest, older] = fixture.finds
  let shpdVersion = '4.0.4'
  let fail = true
  await page.route('**/cluster/lobby?view=community*', (route) => {
    const cursor = new URL(route.request().url()).searchParams.get('before')
    if (cursor && fail) {
      fail = false
      return route.fulfill({ status: 503 })
    }
    return route.fulfill({
      json: {
        ...fixture,
        shpdVersion,
        searches: [],
        finds:
          shpdVersion !== '4.0.4'
            ? [{ ...older, id: 1 }]
            : cursor === '2'
              ? [{ ...older, id: 1, foundAt: fixture.now - 14 * 86_400_000 }]
              : [{ ...latest, id: 2 }],
        before: shpdVersion === '4.0.4' && !cursor ? 2 : undefined,
      },
    })
  })
  await page.goto('/community')
  const button = (name: string) => page.getByRole('button', { name })
  const refresh = button('Refresh community')
  await expect(
    page.getByRole('heading', { name: 'All-time leaderboard' })
  ).toBeVisible()
  await button('Browse found seeds').click()
  await expect(page.getByText(/Shattered Pixel Dungeon 4\.0\.4/)).toBeVisible()
  await page.getByRole('searchbox').fill('redratimp')
  await expect(page.getByText('No matches for these filters.')).toBeVisible()
  await button('Load older finds').click()
  await expect(page.getByRole('alert')).toContainText('older finds')
  await button('Retry loading older finds').click()
  const analyze = page.getByRole('link', { name: 'Analyze RED-RAT-IMP' })
  await expect(analyze).toBeVisible()
  await expect(page.getByText('14d ago')).toBeVisible()
  await expect(button('Load older finds')).toHaveCount(0)
  await refresh.click()
  await expect(refresh).toBeEnabled()
  await expect(analyze).toHaveCount(1)
  shpdVersion = '4.0.5'
  await refresh.click()
  await expect(button('Reload Seed Seeker')).toBeVisible()
  await expect(page.getByText(/Shattered Pixel Dungeon 4\.0\.5/)).toBeVisible()
  await expect(analyze).toHaveCount(0)
  await expect(page.getByText('Curious Pewter Giant Piranha')).toBeVisible()
})

import { openOptions, openPresets, sectionToggle } from './helpers/advanced'
import { openApp } from './helpers/app'
import { expect, type Locator, test } from './helpers/test'

async function stripLength(control: Locator, aspect: number) {
  const dimensions = await control.evaluate(async (element) => {
    const image = new Image()
    image.src = getComputedStyle(element, '::before').backgroundImage.slice(
      5,
      -2
    )
    await image.decode()
    return { width: image.naturalWidth, height: image.naturalHeight }
  })
  return dimensions.width / dimensions.height / aspect
}

function frame(control: Locator) {
  return control.evaluate((element) => {
    const x = getComputedStyle(element, '::before').backgroundPositionX
    return (Number.parseFloat(x) * 12) / 100
  })
}

test('fields, menus and buttons have square corners', async ({ page }) => {
  await openApp(page)
  const search = page.getByLabel('Search all items')
  await expect(search).toHaveCSS('border-radius', '0px')
  await expect(page.locator('.item-search')).toHaveCSS('border-radius', '0px')
  await expect(page.getByRole('button', { name: 'Find seeds' })).toHaveCSS(
    'border-radius',
    '0px'
  )
  await search.fill('wealth ring')
  await expect(page.getByRole('option')).toHaveCSS('border-radius', '0px')
  await search.press('Escape')
  await openPresets(page)
  const preset = page
    .getByRole('list', { name: 'Included presets' })
    .getByRole('button')
    .first()
  await expect(preset).toHaveCSS('border-radius', '0px')
  await page.getByText('Presets & files', { exact: true }).click()
  await openOptions(page)
  await sectionToggle(page, 'Wandmaker').click()
  const picker = page.getByLabel('Quest', { exact: true })
  await expect(picker).toHaveCSS('border-radius', '0px')
  await picker.click()
  await expect(page.getByRole('listbox')).toHaveCSS('border-radius', '0px')
  await page.keyboard.press('Escape')
  await page.getByRole('tab', { name: 'Analyze', exact: true }).click()
  await expect(page.getByLabel('Enter your seed')).toHaveCSS(
    'border-radius',
    '0px'
  )
})

test('gem light follows the slider and reduced motion keeps it still', async ({
  page,
}) => {
  await openApp(page)
  const slider = page.getByRole('slider', { name: 'Floor limit' })
  expect(await stripLength(slider, 1)).toBe(13)
  expect(await frame(slider)).toBe(0)
  await slider.press('Home')
  expect(await frame(slider)).toBe(0)
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  await slider.press('End')
  await expect.poll(() => frame(slider)).toBe(12)
  await slider.press('Home')
  await expect.poll(() => frame(slider)).toBe(0)
})

test('the switch steps through whole frames and reverses on a second click', async ({
  page,
}) => {
  await openApp(page)
  await openOptions(page)
  const toggle = page.getByRole('switch', { name: 'AutoTrinket' })
  expect(await stripLength(toggle, 2)).toBe(13)
  await expect(toggle).toBeChecked()
  expect(
    await toggle.evaluate(
      (node) => getComputedStyle(node, '::before').transitionProperty
    )
  ).toBe('none')
  expect(await frame(toggle)).toBe(12)
  await toggle.press('Space')
  await expect(toggle).not.toBeChecked()
  expect(await frame(toggle)).toBe(0)
  await expect(toggle).toBeFocused()

  await page.emulateMedia({ reducedMotion: 'no-preference' })
  // Seek between frames to catch interpolation or a seam on reversal.
  const frames = await toggle.evaluate(async (button) => {
    if (!(button instanceof HTMLButtonElement)) throw new Error('No switch')
    button.click()
    await new Promise(requestAnimationFrame)
    const transition = button
      .getAnimations({ subtree: true })
      .find(
        (animation) =>
          animation instanceof CSSTransition &&
          animation.transitionProperty === '--gem-frame'
      )
    if (!transition?.effect) throw new Error('Missing switch transition')
    transition.pause()
    const duration = Number(transition.effect.getTiming().duration)
    return [0.2, 2.2, 4.2, 9.2, 11.9, 6.2].map((i) => {
      transition.currentTime = (duration * i) / 12
      const x = getComputedStyle(button, '::before').backgroundPositionX
      return (Number.parseFloat(x) * 12) / 100
    })
  })
  expect(frames.map(Math.round)).toEqual([0, 2, 4, 9, 12, 6])
  for (const position of frames)
    expect(position).toBeCloseTo(Math.round(position))
  await toggle.click()
  await expect(toggle).not.toBeChecked()
  await expect.poll(() => frame(toggle)).toBe(0)
})

test('the switch still moves when forced colors hide the artwork', async ({
  page,
}) => {
  await openApp(page)
  await page.emulateMedia({ forcedColors: 'active' })
  await openOptions(page)
  const toggle = page.getByRole('switch', { name: 'AutoTrinket' })
  const thumb = toggle.locator('[data-slot=switch-thumb]')
  const position = () =>
    thumb.evaluate((node) => node.getBoundingClientRect().x)
  const on = await position()
  expect(
    await toggle.evaluate((node) => getComputedStyle(node, '::before').content)
  ).toBe('none')
  await toggle.press('Space')
  await expect(toggle).not.toBeChecked()
  await expect.poll(position).toBeLessThan(on)
})

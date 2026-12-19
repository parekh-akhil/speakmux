import { expect, test } from './fixtures';

test.describe('The frame of every page', () => {
  test('home says the gateway runs and leads to both playgrounds', async ({ page, checkA11y }) => {
    await page.goto('/');
    await expect(
      page.getByRole('heading', { level: 1, name: 'Your speech gateway is running' }),
    ).toBeVisible();
    await expect(page.getByText('Running', { exact: true }).filter({ visible: true })).toHaveCount(
      1,
    );
    await checkA11y();
    await page.getByRole('link', { name: 'Open Listen' }).click();
    await expect(page).toHaveURL(/\/listen$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Listen' })).toBeFocused();
  });

  test('the theme is kept across visits and applied before the page draws', async ({
    page,
    isMobile,
  }) => {
    await page.goto('/');
    if (isMobile) {
      await page.getByRole('button', { name: /Theme: Auto/ }).click();
      await page.getByRole('button', { name: /Theme: Light/ }).click();
    } else {
      await page.getByText('Dark', { exact: true }).click();
    }
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  });

  test('a path the page does not have says so, inside the frame', async ({ page }) => {
    await page.goto('/no-such-page');
    await expect(page.getByRole('heading', { name: 'There is no page here' })).toBeVisible();
    await expect(page.getByRole('navigation', { name: 'Main' }).first()).toBeVisible();
  });

  test('the skip link leads to the page', async ({ page, isMobile, browserName }) => {
    test.skip(isMobile || browserName === 'webkit', 'needs a keyboard that moves focus with Tab');
    await page.goto('/speak');
    await expect(page.getByRole('heading', { level: 1, name: 'Speak' })).toBeVisible();
    const skip = page.getByRole('link', { name: 'Skip to the page' });
    // The skip link is the first stop of the Tab key.
    await page.keyboard.press('Tab');
    await expect(skip).toBeFocused();
    await expect(skip).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page.locator('main')).toBeFocused();
  });

  test('the page carries its security headers', async ({ request }) => {
    const response = await request.get('/speak', { headers: { accept: 'text/html' } });
    expect(response.headers()['content-security-policy']).toContain("default-src 'none'");
    expect(response.headers()['x-content-type-options']).toBe('nosniff');
  });
});

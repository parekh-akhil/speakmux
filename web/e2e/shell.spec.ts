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

  test('the theme is at the top right, kept across visits and applied before the page draws', async ({
    page,
  }) => {
    await page.goto('/');
    const theme = page.getByRole('button', { name: /^Theme: Auto/ }).filter({ visible: true });
    await expect(theme).toHaveCount(1);
    const box = await theme.boundingBox();
    const width = page.viewportSize()?.width ?? 0;
    expect(box).not.toBeNull();
    expect(box!.x + box!.width).toBeGreaterThan(width - 80);
    expect(box!.y).toBeLessThan(80);
    await theme.click();
    await page
      .getByRole('button', { name: /^Theme: Light/ })
      .filter({ visible: true })
      .click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  });

  test('the sidebar collapses to icons, says so, and stays collapsed', async ({
    page,
    isMobile,
    checkA11y,
  }) => {
    test.skip(isMobile, 'a phone has no sidebar');
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/');
    const toggle = page.getByRole('button', { name: 'Full menu' });
    const speak = page.getByRole('navigation', { name: 'Main' }).getByRole('link', {
      name: 'Speak',
    });
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    await expect(toggle).toHaveAttribute('aria-controls', 'sidebar');
    const wide = (await speak.boundingBox())!.width;

    await toggle.click();
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await expect(page.locator('html')).toHaveAttribute('data-sidebar', 'collapsed');
    // The link keeps its name for a screen reader, and shows only its icon.
    // WebKit can lay the page out a frame after the attribute changes, so the
    // width is read until it settles.
    await expect(speak).toBeVisible();
    await expect.poll(async () => (await speak.boundingBox())!.width).toBeLessThan(wide / 2);
    await checkA11y();

    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-sidebar', 'collapsed');
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');

    await toggle.click();
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    await expect(page.locator('html')).not.toHaveAttribute('data-sidebar', 'collapsed');
    await page.reload();
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  });

  test('the sidebar shows no scrollbar, also on a short window', async ({ page, isMobile }) => {
    test.skip(isMobile, 'a phone has no sidebar');
    await page.setViewportSize({ width: 1280, height: 600 });
    await page.goto('/');
    const panel = page.locator('#sidebar > div');
    const [scrollbar, thumb] = await panel.evaluate((element: HTMLElement) => [
      getComputedStyle(element).scrollbarWidth,
      element.offsetWidth - element.clientWidth,
    ]);
    expect(scrollbar).toBe('none');
    expect(thumb).toBe(0);
    // Every page of the menu can still be reached.
    await page.getByRole('button', { name: 'Sign out' }).filter({ visible: true }).focus();
    await expect(
      page.getByRole('button', { name: 'Sign out' }).filter({ visible: true }),
    ).toBeInViewport();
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

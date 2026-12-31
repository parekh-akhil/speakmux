/**
 * Pictures of each page, compared with the ones in e2e/__screenshots__.
 * They are taken in the pinned Playwright container, so fonts and drawing
 * are the same on every machine: `npm run test:visual` runs it there.
 */
import { expect, ready, test } from './fixtures';
import {
  ACCESS_KEYS,
  ACTIVITY,
  CLONED_VOICES,
  METRICS,
  TELEMETRY,
  TODAY,
  USAGE,
} from './usage-data';

const PAGES = [
  '/',
  '/speak',
  '/listen',
  '/talk',
  '/activity',
  '/usage',
  '/services',
  '/routes',
  '/voices',
  '/access-keys',
  '/health-check',
  '/sign-in',
];
const SIZES = [
  { name: 'desktop', width: 1280, height: 900 },
  { name: 'phone', width: 390, height: 844 },
];

for (const scheme of ['light', 'dark'] as const) {
  for (const size of SIZES) {
    for (const path of PAGES) {
      const name = `${path === '/' ? 'home' : path.slice(1)}-${size.name}-${scheme}.png`;
      test(name, async ({ page, browser }) => {
        if (path === '/sign-in') {
          // Sign in is drawn for a visitor who is signed out.
          const context = await browser.newContext({
            storageState: { cookies: [], origins: [] },
            baseURL: 'http://127.0.0.1:18080',
          });
          page = await context.newPage();
        }
        // Requests other tests send must not change a picture.
        await page.route('**/admin/api/usage?*', (route) =>
          route.fulfill({ json: path === '/' ? TODAY : USAGE }),
        );
        await page.route('**/admin/api/activity?*', (route) => route.fulfill({ json: ACTIVITY }));
        await page.route('**/admin/api/access-keys', (route) =>
          route.fulfill({ json: ACCESS_KEYS }),
        );
        await page.route('**/admin/api/cloned-voices', (route) =>
          route.fulfill({ json: CLONED_VOICES }),
        );
        await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
        await page.setViewportSize({ width: size.width, height: size.height });
        await page.goto(path);
        if (path === '/speak' || path === '/listen') await ready(page);
        // The editing controls come once the page knows it may change settings.
        if (path === '/services') {
          await expect(page.getByRole('button', { name: 'Add a service' })).toBeVisible();
        }
        if (path === '/access-keys') {
          await expect(page.getByRole('switch', { name: 'Require a key from apps' })).toBeVisible();
        }
        if (path === '/routes') {
          await expect(page.getByRole('button', { name: 'Rename' }).first()).toBeVisible();
        }
        await page.evaluate(() => document.fonts.ready);
        await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
        await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
        await expect(page).toHaveScreenshot(name, {
          fullPage: true,
          // The time of the last check changes on every run.
          mask: [page.getByText(/^Checked at /)],
        });
      });
    }
  }
}

for (const scheme of ['light', 'dark'] as const) {
  const name = `services-add-key-desktop-${scheme}.png`;
  test(name, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto('/services');
    await page.getByRole('button', { name: 'Add a service' }).click();
    const dialog = page.getByRole('dialog', { name: 'Add a service' });
    await dialog.getByRole('button', { name: /Which service/ }).click();
    await page.getByRole('option', { name: /Groq/ }).click();
    await dialog.getByRole('button', { name: 'Next' }).click();
    await expect(dialog.getByText('Step 2 of 3')).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    await expect(page).toHaveScreenshot(name);
  });
}

for (const scheme of ['light', 'dark'] as const) {
  const name = `home-desktop-collapsed-${scheme}.png`;
  test(name, async ({ page }) => {
    await page.route('**/admin/api/usage?*', (route) => route.fulfill({ json: TODAY }));
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto('/');
    await page.getByRole('button', { name: 'Full menu' }).click();
    await expect(page.locator('html')).toHaveAttribute('data-sidebar', 'collapsed');
    // Off the button, so its tooltip is not in the picture.
    await page.mouse.move(640, 880);
    await page.evaluate(() => document.fonts.ready);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
    await expect(page).toHaveScreenshot(name);
  });
}

// Health check with monitoring on and the usage counts, which a version
// without an address for them does not show.
for (const scheme of ['light', 'dark'] as const) {
  for (const size of SIZES) {
    const name = `health-check-telemetry-${size.name}-${scheme}.png`;
    test(name, async ({ page }) => {
      await page.route('**/admin/api/metrics', (route) => route.fulfill({ json: METRICS }));
      await page.route('**/admin/api/telemetry', (route) => route.fulfill({ json: TELEMETRY }));
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
      await page.setViewportSize({ width: size.width, height: size.height });
      await page.goto('/health-check');
      await page.evaluate(() => document.fonts.ready);
      await expect(page.getByRole('switch', { name: 'Send it once a week' })).toBeVisible();
      await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
      await expect(page).toHaveScreenshot(name, {
        fullPage: true,
        mask: [page.getByText(/^Checked at /)],
      });
    });
  }
}

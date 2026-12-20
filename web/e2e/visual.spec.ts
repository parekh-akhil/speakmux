/**
 * Pictures of each page, compared with the ones in e2e/__screenshots__.
 * They are taken in the pinned Playwright container, so fonts and drawing
 * are the same on every machine: `npm run test:visual` runs it there.
 */
import { expect, ready, test } from './fixtures';
import { ACTIVITY, TODAY, USAGE } from './usage-data';

const PAGES = [
  '/',
  '/speak',
  '/listen',
  '/activity',
  '/usage',
  '/services',
  '/routes',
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
        await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
        await page.setViewportSize({ width: size.width, height: size.height });
        await page.goto(path);
        if (path === '/speak' || path === '/listen') await ready(page);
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

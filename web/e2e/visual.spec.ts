/**
 * Pictures of each page, compared with the ones in e2e/__screenshots__.
 * They are taken in the pinned Playwright container, so fonts and drawing
 * are the same on every machine: `npm run test:visual` runs it there.
 */
import { expect, ready, test } from './fixtures';

const PAGES = ['/', '/speak', '/listen'];
const SIZES = [
  { name: 'desktop', width: 1280, height: 900 },
  { name: 'phone', width: 390, height: 844 },
];

for (const scheme of ['light', 'dark'] as const) {
  for (const size of SIZES) {
    for (const path of PAGES) {
      const name = `${path === '/' ? 'home' : path.slice(1)}-${size.name}-${scheme}.png`;
      test(name, async ({ page }) => {
        await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
        await page.setViewportSize({ width: size.width, height: size.height });
        await page.goto(path);
        if (path !== '/') await ready(page);
        await page.evaluate(() => document.fonts.ready);
        await expect(page).toHaveScreenshot(name, { fullPage: true });
      });
    }
  }
}

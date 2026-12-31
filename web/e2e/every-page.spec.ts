/**
 * Every page, checked for what the milestone's rules ask of all of them:
 * nothing scrolls sideways at 320 pixels wide or with the text at 200 %
 * (1280 pixels at twice the size, which lays out as 640), and in the pseudo
 * language every text the page wrote is translated and still fits, with axe.
 * Requests other tests send must not change what is checked, so Activity,
 * Usage, Cloned voices, Access keys and the cards of telemetry get fixed answers.
 */
import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { PAGES } from './pages';
import { ACCESS_KEYS, ACTIVITY, CLONED_VOICES, METRICS, TELEMETRY, USAGE } from './usage-data';

test.beforeEach(async ({ page }, testInfo) => {
  test.skip(testInfo.project.name !== 'chromium', 'the layout rules are checked in one browser');
  await page.route('**/admin/api/usage?*', (route) => route.fulfill({ json: USAGE }));
  await page.route('**/admin/api/activity?*', (route) => route.fulfill({ json: ACTIVITY }));
  await page.route('**/admin/api/access-keys', (route) => route.fulfill({ json: ACCESS_KEYS }));
  await page.route('**/admin/api/cloned-voices', (route) => route.fulfill({ json: CLONED_VOICES }));
  await page.route('**/admin/api/metrics', (route) => route.fulfill({ json: METRICS }));
  await page.route('**/admin/api/telemetry', (route) => route.fulfill({ json: TELEMETRY }));
});

/** Opens `path` and waits until it has drawn what it loads. */
async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  await page.evaluate(() => document.fonts.ready);
}

/** How many pixels the page scrolls sideways, beyond the window. */
function sideways(page: Page): Promise<number> {
  return page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
}

for (const width of [320, 640]) {
  test(`no page scrolls sideways at ${width} pixels`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    for (const path of PAGES) {
      await open(page, path);
      expect(await sideways(page), path).toBeLessThanOrEqual(0);
    }
  });
}

test('every page in the pseudo language is translated, fits, and passes axe', async ({
  page,
  checkA11y,
}) => {
  await page.addInitScript(() => window.localStorage.setItem('speakmux.language', 'pseudo'));
  await page.setViewportSize({ width: 390, height: 844 });
  for (const path of PAGES) {
    await open(page, path);
    // Text the page wrote is changed letter by letter, so a sentence of plain
    // lowercase English words was not translated. Names, models, codes and
    // dates come from the gateway or the browser and are left as they are.
    const untranslated = await page.evaluate(() => {
      const found: string[] = [];
      const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const text = node.textContent ?? '';
        const parent = node.parentElement;
        if (!parent || parent.closest('code, pre, kbd, svg, noscript, textarea, [translate="no"]'))
          continue;
        if (parent.closest('[hidden], [aria-hidden="true"]')) continue;
        if (/\b[a-z]{3,}\s+[a-z]{3,}\b/.test(text) && !/\p{M}/u.test(text.normalize('NFD'))) {
          found.push(text.trim());
        }
      }
      return found;
    });
    expect(untranslated, path).toEqual([]);
    expect(await sideways(page), path).toBeLessThanOrEqual(0);
    await checkA11y();
  }
});

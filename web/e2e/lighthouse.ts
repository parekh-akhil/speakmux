/**
 * Lighthouse on every page, as an admin sees it: a Chromium with its
 * debugging port open signs in, and Lighthouse measures each page in that
 * same browser, with the desktop settings and the session kept between runs.
 * Run it on its own, so other tests do not slow the page it measures:
 * `npx playwright test --config playwright.lighthouse.config.ts`.
 *
 * Each page must score 0.95 or more in performance, accessibility and best
 * practices, paint its largest element within 1.5 s, shift its layout by no
 * more than 0.05, and block the main thread for no more than 200 ms (which
 * stands in for Interaction to Next Paint, as nobody clicks in a test). The
 * numbers are written to test-results/lighthouse.md.
 */
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium, expect, test } from '@playwright/test';
import lighthouse, { desktopConfig } from 'lighthouse';
import { ADMIN_PASSWORD } from './admin';
import { PAGES } from './pages';

const PORT = 9333;
const BASE = 'http://127.0.0.1:18080';

const SCORES = ['performance', 'accessibility', 'best-practices'] as const;
const MIN_SCORE = 0.95;
/** Largest Contentful Paint, Cumulative Layout Shift and Total Blocking Time. */
const LIMITS = {
  'largest-contentful-paint': 1500,
  'cumulative-layout-shift': 0.05,
  'total-blocking-time': 200,
} as const;

test('every page meets the Lighthouse budgets', async () => {
  test.setTimeout(10 * 60_000);
  // A persistent profile, because Lighthouse opens its tabs in the browser's
  // own profile, where the session cookie must be.
  const profile = mkdtempSync(join(tmpdir(), 'speakmux-lighthouse-'));
  const browser = await chromium.launchPersistentContext(profile, {
    args: [`--remote-debugging-port=${PORT}`],
  });
  try {
    const page = await browser.newPage();
    await page.goto(`${BASE}/sign-in`);
    await page.getByLabel('Admin password').fill(ADMIN_PASSWORD);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(
      page.getByRole('heading', { level: 1, name: /Your speech gateway/ }),
    ).toBeVisible();

    const rows: string[] = [];
    const problems: string[] = [];
    for (const path of PAGES) {
      const result = await lighthouse(
        `${BASE}${path}`,
        { port: PORT, logLevel: 'error', disableStorageReset: true },
        desktopConfig,
      );
      if (!result) throw new Error(`Lighthouse returned nothing for ${path}`);
      const { categories, audits, runtimeError } = result.lhr;
      if (runtimeError) problems.push(`${path}: ${runtimeError.message}`);
      // Measured as the admin sees it, not the sign-in page it would send a
      // stranger to.
      const shown = new URL(result.lhr.finalDisplayedUrl).pathname;
      if (shown !== path) problems.push(`${path}: Lighthouse was shown ${shown}`);
      const scores = SCORES.map((name) => categories[name]?.score ?? 0);
      SCORES.forEach((name, index) => {
        const score = scores[index] ?? 0;
        if (score < MIN_SCORE) problems.push(`${path}: ${name} ${score}`);
      });
      const measures = Object.entries(LIMITS).map(([name, limit]) => {
        const value = audits[name]?.numericValue ?? Number.POSITIVE_INFINITY;
        if (value > limit) problems.push(`${path}: ${name} ${value} over ${limit}`);
        return value;
      });
      const [lcp, cls, tbt] = measures;
      rows.push(
        `| ${path} | ${scores.map((s) => Math.round(s * 100)).join(' | ')} | ` +
          `${Math.round(lcp ?? 0)} ms | ${(cls ?? 0).toFixed(3)} | ${Math.round(tbt ?? 0)} ms |`,
      );
    }

    mkdirSync('test-results', { recursive: true });
    writeFileSync(
      'test-results/lighthouse.md',
      [
        '| Page | Performance | Accessibility | Best practices | Largest paint | Layout shift | Blocking time |',
        '| --- | --: | --: | --: | --: | --: | --: |',
        ...rows,
        '',
      ].join('\n'),
    );
    expect(problems).toEqual([]);
  } finally {
    await browser.close();
    rmSync(profile, { recursive: true, force: true });
  }
});

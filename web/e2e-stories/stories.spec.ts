/**
 * Every story in the built Storybook, in light and dark, passes axe for
 * WCAG 2.2 A and AA and logs no error.
 *
 * The accessibility addon runs its own axe check after every render, and axe
 * refuses a second run while one is going, so the page is opened with the
 * addon's check switched to manual and only this test's check runs.
 */
import { readFileSync } from 'node:fs';
import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';

interface Entry {
  id: string;
  type: string;
}

const index = JSON.parse(readFileSync('storybook-static/index.json', 'utf8')) as {
  entries: Record<string, Entry>;
};
const stories = Object.values(index.entries).filter((entry) => entry.type === 'story');

test('the built Storybook has stories', () => {
  expect(stories.length).toBeGreaterThan(0);
});

for (const theme of ['light', 'dark']) {
  for (const story of stories) {
    test(`${story.id} in ${theme}`, async ({ page }) => {
      const errors: string[] = [];
      page.on('pageerror', (error) => errors.push(error.message));
      await page.goto(
        `/iframe.html?id=${story.id}&viewMode=story&globals=theme:${theme};a11y.manual:!true`,
      );
      await expect(page.locator('#storybook-root > *').first()).toBeAttached();
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
      const results = await new AxeBuilder({ page })
        .include('#storybook-root')
        .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
        .analyze();
      const found = results.violations.map(
        (violation) =>
          `${violation.id}: ${violation.nodes.map((node) => node.target.join(' ')).join(', ')}`,
      );
      expect(found).toEqual([]);
      expect(errors).toEqual([]);
    });
  }
}

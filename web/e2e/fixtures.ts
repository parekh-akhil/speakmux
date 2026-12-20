/**
 * What every end-to-end test checks besides its own steps: the page breaks
 * none of its security policy and logs no error, and axe finds no WCAG 2.2
 * A or AA violation where the test asks for a check.
 */
import AxeBuilder from '@axe-core/playwright';
import { test as base, expect, type Page } from '@playwright/test';

interface Fixtures {
  /** Runs axe on the page as it is now. */
  checkA11y: () => Promise<void>;
  /**
   * The answer statuses a test expects, such as 401 for a wrong password:
   * browsers log each failed answer as an error, and these are not one.
   */
  expectedStatuses: number[];
}

export const test = base.extend<Fixtures>({
  expectedStatuses: [[], { option: true }],
  page: async ({ page, expectedStatuses }, use) => {
    const problems: string[] = [];
    await page.addInitScript(() => {
      document.addEventListener('securitypolicyviolation', (event) => {
        console.error(`CSP violation: ${event.violatedDirective} ${event.blockedURI}`);
      });
    });
    const expected = expectedStatuses.map((status) => `status of ${status}`);
    page.on('console', (message) => {
      if (message.type() !== 'error') return;
      const text = message.text();
      if (expected.some((status) => text.includes(status))) return;
      problems.push(text);
    });
    page.on('pageerror', (error) => problems.push(error.message));
    await use(page);
    expect(problems, 'console errors and policy violations').toEqual([]);
  },
  checkA11y: async ({ page }, use) => {
    await use(async () => {
      const results = await new AxeBuilder({ page })
        .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
        // React Aria's own announcer: for a few seconds after a pending
        // button goes away, it holds a node that names that button by id.
        .exclude('[data-live-announcer]')
        .analyze();
      const found = results.violations.map(
        (violation) =>
          `${violation.id}: ${violation.nodes.map((node) => node.target.join(' ')).join(', ')}`,
      );
      expect(found).toEqual([]);
    });
  },
});

export { expect };

/** Waits until the page has its routes and services. */
export async function ready(page: Page): Promise<void> {
  await expect(page.getByRole('button', { name: /Route or service/ }).first()).not.toHaveText('');
}

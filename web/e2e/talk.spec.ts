/**
 * A conversation on Talk, with Chromium's fake microphone, which plays a
 * sentence (see playwright.config.ts). The fake provider hears, thinks and speaks.
 * Firefox and WebKit have no fake microphone that Playwright switches on, so
 * they skip it.
 */
import { expect, test } from './fixtures';

test.describe('Talk', () => {
  test('holds a conversation with a voice agent', async ({
    page,
    context,
    browserName,
    checkA11y,
  }) => {
    test.skip(browserName !== 'chromium', "needs Chromium's fake microphone");
    await context.grantPermissions(['microphone']);
    await page.goto('/talk');
    await expect(page.getByRole('heading', { level: 1, name: 'Talk' })).toBeVisible();
    await expect(page.getByRole('button', { name: /Voice agent/ })).toContainText('helper');
    await checkA11y();

    await page.getByRole('button', { name: 'Start talking' }).click();
    const said = page.getByRole('list', { name: 'What was said' });
    await expect(said.getByText('What is the weather in Mumbai today?').first()).toBeVisible();
    await expect(said.getByText(/It is warm in Mumbai today\./).first()).toBeVisible();
    await checkA11y();

    await page.getByRole('button', { name: 'End the conversation' }).click();
    await expect(page.getByRole('button', { name: 'Start talking' })).toBeVisible();
    await expect(said).toBeVisible();
  });
});

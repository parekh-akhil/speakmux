/**
 * Recording on Listen, with Chromium's fake microphone, which plays a sentence
 * (see playwright.config.ts). Firefox and WebKit have no fake microphone that
 * Playwright switches on, so they skip it.
 */
import { expect, ready, test } from './fixtures';

test.describe('Recording on Listen', () => {
  test('stops when Stop is pressed and gives the recording to send', async ({
    page,
    context,
    browserName,
    checkA11y,
  }) => {
    test.skip(browserName !== 'chromium', "needs Chromium's fake microphone");
    await context.grantPermissions(['microphone']);
    await page.goto('/listen');
    await ready(page);

    await page.getByRole('button', { name: 'Start recording' }).click();
    await expect(page.getByRole('status').filter({ hasText: 'Recording' })).toBeVisible();
    await checkA11y();
    // Let it record for a moment, so the clip is not empty.
    await expect(page.getByRole('status').filter({ hasText: /Recording 0:01/ })).toBeVisible();

    await page.getByRole('button', { name: 'Stop recording' }).click();
    await expect(page.getByRole('button', { name: 'Stop recording' })).toHaveCount(0);
    await expect(page.getByText('Your recording')).toBeVisible();
    await page.getByRole('button', { name: 'Get the words' }).click();
    await expect(page.getByRole('region', { name: 'Results' })).toBeVisible();
  });
});

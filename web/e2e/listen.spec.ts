import { expect, ready, test } from './fixtures';

test.describe('Listen', () => {
  test('transcribes a sample clip and measures it against what was said', async ({
    page,
    checkA11y,
  }) => {
    await page.goto('/listen');
    await expect(page.getByRole('heading', { level: 1, name: 'Listen' })).toBeVisible();
    await ready(page);
    await checkA11y();

    await page.getByRole('button', { name: /Or use a sample clip/ }).click();
    await page.getByRole('option', { name: 'English: the weather in Mumbai' }).click();
    await expect(page.getByRole('button', { name: 'Play en-weather.wav' })).toBeVisible();
    await page.getByRole('button', { name: 'Get the words' }).click();

    const results = page.getByRole('region', { name: 'Results' });
    await expect(results.getByText('What is the weather in Mumbai today?')).toBeVisible();
    await expect(results.getByText(/Language: English\./)).toBeVisible();
    await expect(results.getByText(/Word error rate 0%/)).toBeVisible();
    await expect(
      results.getByText('busy could not answer with whisper-small: it is out of quota for now.'),
    ).toBeVisible();
    await checkA11y();
  });

  test('asks for a recording first', async ({ page }) => {
    await page.goto('/listen');
    await ready(page);
    await page.getByRole('button', { name: 'Get the words' }).click();
    const message = page.getByText(/Add a recording first/);
    await expect(message).toBeVisible();
    await expect(message).toHaveAttribute('role', 'alert');
  });

  test('shows when each word was said', async ({ page }) => {
    await page.goto('/listen');
    await ready(page);
    await page.getByRole('button', { name: /Or use a sample clip/ }).click();
    await page.getByRole('option', { name: 'English: the weather in Mumbai' }).click();
    await page.getByRole('button', { name: 'More options' }).click();
    await page.getByText('Show when each word was said').click();
    await page.getByRole('button', { name: 'Get the words' }).click();
    await page.getByRole('button', { name: 'When each word was said' }).click();
    await expect(page.getByRole('listitem').filter({ hasText: 'Mumbai' })).toBeVisible();
  });
});

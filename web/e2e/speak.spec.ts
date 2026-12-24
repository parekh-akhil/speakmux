import { expect, ready, test } from './fixtures';

test.describe('Speak', () => {
  test('speaks the sample text through a route that falls back', async ({ page, checkA11y }) => {
    await page.goto('/speak');
    await expect(page.getByRole('heading', { level: 1, name: 'Speak' })).toBeVisible();
    await ready(page);
    await checkA11y();

    await page.getByRole('textbox', { name: 'Voice' }).fill('alloy');
    await page.getByRole('button', { name: 'Speak it' }).click();

    const results = page.getByRole('region', { name: 'Results' });
    await expect(results.getByRole('button', { name: 'Play speech from local' })).toBeVisible();
    await expect(
      results.getByText('busy could not answer with piper-en: it is out of quota for now.'),
    ).toBeVisible();
    await expect(results.getByText(/local answered with piper-en/)).toBeVisible();
    await expect(results.getByText('0:01')).toBeVisible();
    await checkA11y();
  });

  test('plays the answer as it arrives', async ({ page, checkA11y }) => {
    await page.goto('/speak');
    await ready(page);
    await page.getByRole('textbox', { name: 'Voice' }).fill('alloy');
    await page.getByRole('button', { name: 'More options' }).click();
    await page.getByText('Play as it arrives').click();
    await expect(page.getByRole('switch', { name: 'Play as it arrives' })).toBeChecked();
    await checkA11y();
    await page.getByRole('button', { name: 'Speak it' }).click();

    const results = page.getByRole('region', { name: 'Results' });
    await expect(results.getByRole('button', { name: 'Play speech from local' })).toBeVisible();
    await expect(results.getByText(/^First sound after .+, all of it after .+\.$/)).toBeVisible();
    await expect(results.getByText(/local answered with piper-en/)).toBeVisible();
    await expect(results.getByText('0:01')).toBeVisible();
    await checkA11y();

    await page.goto('/activity');
    await expect(page.getByText('Streamed', { exact: true }).first()).toBeVisible();
  });

  test('compares two services side by side', async ({ page }) => {
    await page.goto('/speak');
    await ready(page);
    await page.getByText('Compare services side by side').click();
    await page.getByRole('button', { name: 'Add another' }).click();
    for (const field of await page.getByRole('textbox', { name: 'Voice' }).all()) {
      await field.fill('alloy');
    }
    await page.getByRole('button', { name: 'Speak it' }).click();

    await expect(page.getByRole('region', { name: 'Results' }).getByRole('article')).toHaveCount(2);
    await expect(page.getByRole('button', { name: /Play speech from/ })).toHaveCount(2);
  });

  test('works with the keyboard alone', async ({ page, browserName }) => {
    test.skip(
      browserName === 'webkit',
      'Safari moves focus with Tab only to fields unless the user changes a setting',
    );
    await page.goto('/speak');
    await ready(page);
    await page.getByRole('button', { name: 'A Hindi greeting' }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('textbox', { name: 'Text to speak' })).toHaveValue(/नमस्ते/);
    await expect(page.getByRole('textbox', { name: 'Text to speak' })).toHaveAttribute(
      'lang',
      'hi',
    );

    await page.getByRole('textbox', { name: 'Voice' }).focus();
    await page.keyboard.type('alloy');
    await page.keyboard.press('Enter');

    await expect(page.getByRole('button', { name: 'Play speech from local' })).toBeVisible();
  });

  test('says which field is missing instead of sending nothing', async ({ page }) => {
    await page.goto('/speak');
    await ready(page);
    await page.getByRole('button', { name: 'Speak it' }).click();
    await expect(page.getByRole('textbox', { name: 'Voice' })).toBeFocused();
    await expect(page.getByText('Type a voice name.')).toBeVisible();
  });
});

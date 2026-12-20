import { expect, ready, test } from './fixtures';

test.describe('Activity and Usage', () => {
  test('a request from Speak shows up in Activity, with every service tried', async ({
    page,
    checkA11y,
  }) => {
    await page.goto('/speak');
    await ready(page);
    await page.getByRole('textbox', { name: 'Voice' }).fill('alloy');
    await page.getByRole('button', { name: 'Speak it' }).click();
    await expect(page.getByRole('button', { name: 'Play speech from local' })).toBeVisible();

    await page.goto('/activity');
    await expect(page.getByRole('heading', { level: 1, name: 'Activity' })).toBeVisible();
    // The gateway writes requests down in batches, a second apart at most.
    const row = page.getByRole('button', { name: /^Details of everyday-voice/ }).first();
    await expect(async () => {
      await page.reload();
      await expect(row).toBeVisible({ timeout: 1_000 });
    }).toPass({ timeout: 10_000 });
    await checkA11y();

    await row.click();
    const dialog = page.getByRole('dialog', { name: 'One request' });
    await expect(dialog.getByText('It was answered.')).toBeVisible();
    await expect(
      dialog.getByText('busy could not answer with piper-en: it is out of quota for now.'),
    ).toBeVisible();
    await expect(dialog.getByText('No price known')).toBeVisible();
    await checkA11y();
  });

  test('Usage sums the requests by service', async ({ page, checkA11y }) => {
    await page.goto('/speak');
    await ready(page);
    await page.getByRole('textbox', { name: 'Voice' }).fill('alloy');
    await page.getByRole('button', { name: 'Speak it' }).click();
    await expect(page.getByRole('button', { name: 'Play speech from local' })).toBeVisible();

    await page.goto('/usage');
    const services = page.getByRole('region', { name: 'By service' });
    await expect(async () => {
      await page.reload();
      await expect(services.getByText('local', { exact: true })).toBeVisible({ timeout: 1_000 });
    }).toPass({ timeout: 10_000 });
    await expect(page.getByRole('link', { name: 'Download as CSV' })).toBeVisible();
    await checkA11y();
  });

  test('the CSV of the range downloads as a file', async ({ request }) => {
    const answer = await request.get('/admin/api/usage.csv');
    expect(answer.status()).toBe(200);
    expect(answer.headers()['content-type']).toBe('text/csv; charset=utf-8');
    expect((await answer.text()).split('\n')[0]).toContain('id,time_utc,source,side,model');
  });
});

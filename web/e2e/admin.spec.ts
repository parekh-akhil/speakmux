import { expect, test } from './fixtures';

test.describe('The admin pages', () => {
  test('Home lists the setup step left', async ({ page }) => {
    await page.goto('/');
    const steps = page.getByRole('region', { name: 'Finish setting up' });
    await expect(steps.getByText('Protect the gateway with a key')).toBeVisible();
  });

  test('Services shows both services, with keys by name only', async ({ page, checkA11y }) => {
    await page.goto('/services');
    await expect(page.getByRole('region', { name: 'local' })).toBeVisible();
    await expect(page.getByRole('region', { name: 'busy' })).toBeVisible();
    await expect(page.getByText('SPEAKMUX_E2E_KEY').first()).toBeVisible();
    await expect(page.getByText('fake', { exact: true })).toHaveCount(0);
    await checkA11y();
  });

  test('Routes shows each route with its two steps', async ({ page, checkA11y }) => {
    await page.goto('/routes');
    const route = page.getByRole('region', { name: 'everyday-voice' });
    await expect(route.getByText(/^Step 1/)).toBeVisible();
    await expect(route.getByText(/^Step 2/)).toBeVisible();
    await checkA11y();
  });

  test('Health check finds nothing wrong with the file', async ({ page, checkA11y }) => {
    await page.goto('/health-check');
    await expect(page.getByText('No problems found.')).toBeVisible();
    await expect(page.getByText('Every service is available.')).toBeVisible();
    const monitoring = page.getByRole('region', { name: 'Monitoring' });
    await expect(monitoring.getByRole('switch')).not.toBeChecked();
    // No address for usage counts is built in, so nobody is asked for them.
    await expect(page.getByText('Send it once a week')).toHaveCount(0);
    await checkA11y();
  });
});

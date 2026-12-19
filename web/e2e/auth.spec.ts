import { ADMIN_PASSWORD } from './admin';
import { expect, test } from './fixtures';

test.describe('Signing in and out', () => {
  // These start signed out, with their own session.
  test.use({ storageState: { cookies: [], origins: [] } });

  test('a signed-out visitor signs in and lands on the page they asked for', async ({
    page,
    checkA11y,
  }) => {
    await page.goto('/routes');
    await expect(page).toHaveURL(/\/sign-in\?redirect=%2Froutes$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Sign in' })).toBeVisible();
    await checkA11y();
    await page.getByLabel('Admin password').fill(ADMIN_PASSWORD);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page).toHaveURL(/\/routes$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Routes' })).toBeVisible();
  });

  test.describe('a wrong password', () => {
    test.use({ expectedStatuses: [401] });

    test('is refused beside the field', async ({ page, browserName, isMobile }) => {
      // Each wrong try counts toward the slowdown of this address, so one
      // browser is enough.
      test.skip(browserName !== 'chromium' || isMobile, 'one browser tries a wrong password');
      await page.goto('/sign-in');
      await page.getByLabel('Admin password').fill('not the password at all');
      await page.getByRole('button', { name: 'Sign in' }).click();
      await expect(page.getByText('That is not the admin password.')).toBeVisible();
      await expect(page).toHaveURL(/\/sign-in$/);
    });
  });

  test('signing out ends the session and goes back to Sign in', async ({ page, isMobile }) => {
    await page.goto('/sign-in');
    await page.getByLabel('Admin password').fill(ADMIN_PASSWORD);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(
      page.getByRole('heading', { level: 1, name: /Your speech gateway/ }),
    ).toBeVisible();
    if (isMobile) {
      await page.getByRole('button', { name: 'More' }).click();
    }
    await page.getByRole('button', { name: 'Sign out' }).filter({ visible: true }).first().click();
    await expect(page.getByRole('heading', { level: 1, name: 'Sign in' })).toBeVisible();
    await page.goto('/services');
    await expect(page).toHaveURL(/\/sign-in/);
  });

  test('the admin API refuses a request without a session', async ({ request }) => {
    const response = await request.get('/admin/api/status', {
      headers: { 'x-speakmux-request': '1' },
    });
    expect(response.status()).toBe(401);
    const body = (await response.json()) as { error: { code: string } };
    expect(body.error.code).toBe('not_signed_in');
  });
});

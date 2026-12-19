/** Signs in once, so every other test starts as the signed-in admin. */
import { expect, test as setup } from '@playwright/test';
import { ADMIN_PASSWORD, SIGNED_IN } from './admin';

setup('sign in as the admin', async ({ page }) => {
  await page.goto('/sign-in');
  await page.getByLabel('Admin password').fill(ADMIN_PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1, name: /Your speech gateway/ })).toBeVisible();
  await page.context().storageState({ path: SIGNED_IN });
});

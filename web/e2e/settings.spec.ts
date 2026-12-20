/**
 * Changing settings from the page, on the second gateway (port 18082),
 * which runs from its own copy of the settings in e2e/settings/: a key is
 * tested, added and turned off with Undo, a route is reordered and the next
 * request takes the new order, and a hand edit of the file is noticed and
 * reloaded. It runs in one browser, because every run changes the same
 * file.
 */
import { readFileSync, statSync, writeFileSync } from 'node:fs';
import { ADMIN_PASSWORD } from './admin';
import { expect, test } from './fixtures';

const GATEWAY = 'http://127.0.0.1:18082';
const CONFIG = 'e2e/settings/config.toml';
const SECRETS = 'e2e/settings/secrets.toml';

test.describe.configure({ mode: 'serial' });
// A sign-in before the page is signed in, and a save refused after a hand
// edit, are answers the browser logs as failed loads.
test.use({ expectedStatuses: [401, 409] });

test.beforeEach(async ({ page }, testInfo) => {
  test.skip(testInfo.project.name !== 'chromium', 'one browser changes the settings file');
  await page.goto(`${GATEWAY}/sign-in`);
  await page.getByLabel('Admin password').fill(ADMIN_PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1, name: /Your speech gateway/ })).toBeVisible();
});

test('a key is tested, added from the page, turned off and the save undone', async ({
  page,
  checkA11y,
}) => {
  await page.goto(`${GATEWAY}/services`);
  const local = page.getByRole('region', { name: 'local' });
  await local.getByRole('button', { name: 'Test' }).first().click();
  await expect(local.getByText(/^Works/).first()).toBeVisible();

  await local.getByRole('button', { name: 'Add a key' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Key', { exact: true }).fill('zq-e2e-pasted-key-4242');
  await dialog.getByRole('textbox', { name: 'Name it' }).fill('LOCAL_SECOND');
  await dialog.getByRole('button', { name: 'Test the key' }).click();
  await expect(dialog.getByText('Works')).toBeVisible();
  await checkA11y();
  await dialog.getByRole('button', { name: 'Add the key' }).click();

  await expect(page.getByText('Saved and in use')).toBeVisible();
  await expect(local.getByText('LOCAL_SECOND')).toBeVisible();
  await expect(local.getByText('…4242')).toBeVisible();
  await expect(page.getByText('zq-e2e-pasted-key-4242')).toHaveCount(0);
  const file = readFileSync(CONFIG, 'utf8');
  expect(file).toContain('credentials = ["env:SPEAKMUX_E2E_KEY", "secret:LOCAL_SECOND"]');
  expect(file).toContain('# The gateway of the end-to-end tests');
  expect(file).not.toContain('zq-e2e-pasted-key-4242');
  expect(readFileSync(SECRETS, 'utf8')).toContain('LOCAL_SECOND = "zq-e2e-pasted-key-4242"');
  if (process.platform !== 'win32') expect(statSync(SECRETS).mode & 0o777).toBe(0o600);

  await local.getByRole('button', { name: 'Turn off' }).last().click();
  await expect(local.getByText('Off', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(page.getByText('Back to the settings before')).toBeVisible();
  await expect(local.getByText('Off', { exact: true })).toHaveCount(0);
  await checkA11y();
});

test('a route reordered on the page is used by the next request', async ({
  page,
  request,
  checkA11y,
}) => {
  const transcribe = async () => {
    const answer = await request.post(`${GATEWAY}/v1/audio/transcriptions`, {
      multipart: {
        model: 'everyday-listening',
        file: {
          name: 'en-weather.wav',
          mimeType: 'audio/wav',
          buffer: readFileSync('public/samples/en-weather.wav'),
        },
      },
    });
    expect(answer.ok()).toBe(true);
    return answer.headers()['x-speakmux-attempts'] ?? '';
  };
  expect(await transcribe()).toMatch(/^busy\/whisper-small provider_quota/);

  await page.goto(`${GATEWAY}/routes`);
  const route = page.getByRole('region', { name: 'everyday-listening' });
  await route.getByRole('button', { name: 'Move step 2 of everyday-listening up' }).click();
  await expect(page.getByText('1 change not saved yet')).toBeVisible();
  await checkA11y();
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('Saved and in use')).toBeVisible();

  expect(await transcribe()).toBe('local/whisper-small ok');

  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(page.getByText('Back to the settings before')).toBeVisible();
  expect(await transcribe()).toMatch(/^busy\/whisper-small provider_quota/);
});

test('a hand edit is noticed, never overwritten, and reloaded', async ({ page }) => {
  await page.goto(`${GATEWAY}/routes`);
  const route = page.getByRole('region', { name: 'everyday-voice' });
  await expect(route).toBeVisible();
  writeFileSync(
    CONFIG,
    readFileSync(CONFIG, 'utf8').replace(
      '[chains.everyday-voice]\n',
      '[chains.everyday-voice]\ndisplay_name = "Voice, edited by hand"\n',
    ),
  );
  await route.getByText('Tries a failed service again').click();
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('Nothing was saved')).toBeVisible();
  expect(readFileSync(CONFIG, 'utf8')).toContain('Voice, edited by hand');

  await page.getByRole('button', { name: 'Reload from file' }).first().click();
  await expect(page.getByText('Reloaded from the file')).toBeVisible();
  await expect(page.getByRole('region', { name: 'Voice, edited by hand' })).toBeVisible();
});

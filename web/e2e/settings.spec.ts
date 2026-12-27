/**
 * Changing settings from the page, on the second gateway (port 18082),
 * which runs from its own copy of the settings in e2e/settings/: a key is
 * tested, added and turned off with Undo, a route is reordered and the next
 * request takes the new order, a hand edit of the file is noticed and
 * reloaded, and a service's models and a route's services are chosen from
 * what a key's test listed. It runs in one browser, because every run changes the same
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

test('a route made on the page answers with a voice on each service', async ({
  page,
  request,
  checkA11y,
}) => {
  await page.goto(`${GATEWAY}/routes`);
  await page.getByRole('button', { name: 'Add a route' }).click();
  const dialog = page.getByRole('dialog', { name: 'Add a route' });
  await dialog.getByRole('button', { name: /What it does/ }).click();
  await page.getByRole('option', { name: 'Text to speech' }).click();
  await expect(dialog.getByRole('textbox', { name: 'Name apps send' })).toHaveValue('default-tts');
  await dialog.getByRole('button', { name: /Try first/ }).click();
  await page.getByRole('option', { name: 'busy, piper-en' }).click();
  await dialog.getByRole('button', { name: /When it fails, try/ }).click();
  await page.getByRole('option', { name: 'local, piper-en' }).click();
  await dialog.getByRole('textbox', { name: 'Voice on busy, piper-en' }).fill('alloy');
  await dialog.getByRole('textbox', { name: 'Voice on local, piper-en' }).fill('amy');
  await checkA11y();
  await dialog.getByRole('button', { name: 'Add the route' }).click();
  await expect(page.getByText('Saved and in use')).toBeVisible();
  await expect(page.getByRole('region', { name: 'default-tts' })).toBeVisible();

  // The app names no voice: the route's own is used.
  const answer = await request.post(`${GATEWAY}/v1/audio/speech`, {
    data: { model: 'default-tts', input: 'Good morning' },
  });
  expect(answer.ok()).toBe(true);
  expect(answer.headers()['x-speakmux-attempts']).toMatch(
    /^busy\/piper-en provider_quota.*local\/piper-en ok$/,
  );

  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(page.getByText('Back to the settings before')).toBeVisible();
  await expect(page.getByRole('region', { name: 'default-tts' })).toHaveCount(0);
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

test('an app gets its own key, is named in Activity, and is refused once the key is off', async ({
  page,
  request,
  checkA11y,
}) => {
  const app = `Kitchen radio ${Date.now()}`;
  const transcribe = async (key: string | null) => {
    const answer = await request.post(`${GATEWAY}/v1/audio/transcriptions`, {
      headers: key ? { authorization: `Bearer ${key}` } : {},
      multipart: {
        model: 'everyday-listening',
        file: {
          name: 'en-weather.wav',
          mimeType: 'audio/wav',
          buffer: readFileSync('public/samples/en-weather.wav'),
        },
      },
    });
    return answer.status();
  };

  await page.goto(`${GATEWAY}/access-keys`);
  await page.getByRole('button', { name: 'Make a key' }).click();
  await page.getByRole('textbox', { name: /Which app/ }).fill(app);
  await page.getByRole('button', { name: 'Make the key' }).click();
  const shown = page.getByRole('dialog', { name: `The key for ${app}` });
  const key = (await shown.getByTestId('new-key').textContent()) ?? '';
  expect(key).toMatch(/^smx_[0-9a-f]{64}$/);
  await checkA11y();
  await shown.getByRole('button', { name: 'Done' }).click();
  await expect(page.getByText(key)).toHaveCount(0);
  const card = page.getByRole('region', { name: app });
  await expect(card.getByText(`smx_…${key.slice(-4)}`)).toBeVisible();

  // A switch is clicked by its words: its input is hidden.
  await page.getByText('Require a key from apps').click();
  await expect(page.getByText('Saved and in use')).toBeVisible();
  await expect(page.getByRole('switch', { name: 'Require a key from apps' })).toBeChecked();
  expect(readFileSync(CONFIG, 'utf8')).toContain('[server.auth]\nenabled = true');
  expect(await transcribe(null)).toBe(401);
  expect(await transcribe(key)).toBe(200);

  // The usage log writes in batches, a second apart at most.
  await expect(async () => {
    await page.goto(`${GATEWAY}/activity`);
    await expect(page.getByText(`from ${app}`).first()).toBeVisible({ timeout: 1_000 });
  }).toPass({ timeout: 10_000 });

  await page.goto(`${GATEWAY}/access-keys`);
  await page.getByRole('region', { name: app }).getByText('On', { exact: true }).click();
  await expect(page.getByText(`${app} is off. Apps that use it are refused.`)).toBeVisible();
  expect(await transcribe(key)).toBe(401);
  await checkA11y();

  // The other journeys of this gateway call it without a key.
  await page.getByText('Require a key from apps').click();
  await expect(page.getByRole('switch', { name: 'Require a key from apps' })).not.toBeChecked();
  expect(await transcribe(null)).toBe(200);
});

test('models are chosen from what a key can use, and a step gets another service', async ({
  page,
  checkA11y,
}) => {
  await page.goto(`${GATEWAY}/services`);
  const local = page.getByRole('region', { name: 'local' });
  await local.getByRole('button', { name: 'Test' }).first().click();
  await expect(local.getByText('This key can use').first()).toBeVisible();
  await expect(local.getByText('whisper-large-v3', { exact: true }).first()).toBeVisible();

  await local.getByRole('button', { name: 'Choose models' }).click();
  const models = page.getByRole('dialog');
  const large = models.getByRole('switch', { name: 'whisper-large-v3' }).first();
  await expect(large).not.toBeChecked();
  await expect(models.getByText('Its key can use it').first()).toBeVisible();
  await checkA11y();
  await large.press('Space');
  await models.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('Saved and in use')).toBeVisible();
  expect(readFileSync(CONFIG, 'utf8')).toContain(
    'stt_models = ["whisper-small", "whisper-large-v3"]',
  );

  await page.goto(`${GATEWAY}/routes`);
  const route = page.getByRole('region', { name: 'everyday-listening' });
  await route.getByRole('button', { name: 'Add a service to step 1' }).click();
  const pick = page.getByRole('dialog');
  await pick.getByRole('button', { name: /Service$/ }).click();
  await page.getByRole('option', { name: 'local' }).click();
  await pick.getByRole('button', { name: /Model$/ }).click();
  await page.getByRole('option', { name: /^whisper-large-v3/ }).click();
  await checkA11y();
  await pick.getByRole('button', { name: 'Done' }).click();
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('Saved and in use')).toBeVisible();
  expect(readFileSync(CONFIG, 'utf8')).toContain(
    'targets = ["busy/whisper-small", "local/whisper-large-v3"]',
  );

  // Each Undo says the same words, so the file shows when each is done.
  const file = () => readFileSync(CONFIG, 'utf8');
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect.poll(file).not.toContain('local/whisper-large-v3');
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect.poll(file).not.toContain('whisper-large-v3');
  await expect(page.getByText('Back to the settings before')).toBeVisible();
});

/**
 * Deepgram and Gemini through the page, on the third gateway (port 18083),
 * whose two services are sent to the fake provider: each key is tested,
 * each speaks and each listens. The gateway is built with the
 * `fake-addresses` feature, which lets these two kinds take a `base_url`.
 */
import { ADMIN_PASSWORD } from './admin';
import { expect, test } from './fixtures';

const GATEWAY = 'http://127.0.0.1:18083';

// The page reads the session before it is signed in.
test.use({ expectedStatuses: [401] });

test.beforeEach(async ({ page }) => {
  await page.goto(`${GATEWAY}/sign-in`);
  await page.getByLabel('Admin password').fill(ADMIN_PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1, name: /Your speech gateway/ })).toBeVisible();
});

for (const { service, name, voice, listening, listed, heading } of [
  {
    service: 'deepgram',
    name: 'Deepgram',
    voice: 'deepgram-voice',
    listening: 'deepgram-listening',
    listed: ['nova-3', 'aura-2', '2 voices'],
    heading: 'This key can use',
  },
  {
    service: 'gemini',
    name: 'Gemini',
    voice: 'gemini-voice',
    listening: 'gemini-listening',
    listed: ['gemini-3.5-transcribe', 'gemini-3.8-flash-tts'],
    heading: 'Its service lists',
  },
]) {
  test.describe(name, () => {
    test('its key is tested with a call that costs nothing, which lists its models', async ({
      page,
    }) => {
      await page.goto(`${GATEWAY}/services`);
      const card = page.getByRole('region', { name: service });
      await card.getByRole('button', { name: 'Test' }).first().click();
      await expect(card.getByText(/^Works/).first()).toBeVisible();
      await expect(card.getByText(heading)).toBeVisible();
      for (const model of listed) {
        await expect(card.getByText(model, { exact: true }).last()).toBeVisible();
      }
      await expect(card.getByText('gemini-3.5-flash', { exact: true })).toHaveCount(0);
    });

    test('it speaks through its route', async ({ page, checkA11y }) => {
      await page.goto(`${GATEWAY}/speak`);
      const route = page.getByRole('button', { name: /Route or service/ });
      await expect(route).not.toHaveText('');
      await route.click();
      await page.getByRole('option', { name: new RegExp(voice) }).click();
      await expect(page.getByRole('button', { name: /Voice$/ })).not.toHaveText('');
      await page.getByRole('button', { name: 'Speak it' }).click();

      const results = page.getByRole('region', { name: 'Results' });
      await expect(results.getByRole('button', { name: `Play speech from ${name}` })).toBeVisible();
      await expect(results.getByText(new RegExp(`${name} answered with`))).toBeVisible();
      await checkA11y();
    });

    test('it listens through its route', async ({ page }) => {
      await page.goto(`${GATEWAY}/listen`);
      const route = page.getByRole('button', { name: /Route or service/ });
      await expect(route).not.toHaveText('');
      await route.click();
      await page.getByRole('option', { name: new RegExp(listening) }).click();
      await page.getByRole('button', { name: /Or use a sample clip/ }).click();
      await page.getByRole('option', { name: 'English: the weather in Mumbai' }).click();
      await page.getByRole('button', { name: 'Get the words' }).click();

      const results = page.getByRole('region', { name: 'Results' });
      await expect(results.getByText('What is the weather in Mumbai today?')).toBeVisible();
      await expect(results.getByText(new RegExp(`${name} answered with`))).toBeVisible();
    });
  });
}

test.describe('Live transcription', () => {
  test('shows the words while the microphone is on, and then the row in Activity', async ({
    page,
    browserName,
    checkA11y,
  }) => {
    test.skip(browserName !== 'chromium', "needs Chromium's fake microphone");
    await page.goto(`${GATEWAY}/listen`);
    await page.getByText('Live', { exact: true }).click();
    await expect(page.getByRole('button', { name: /Route or service/ })).toContainText(
      'deepgram-listening',
    );
    await page.getByRole('button', { name: 'Start listening' }).click();

    const results = page.getByRole('region', { name: 'Results' });
    await expect(results.getByText('What is the weather in Mumbai today?')).toBeVisible();
    await expect(results.getByText(/First words after/)).toBeVisible();
    await expect(results.getByText(/^About \$/)).toBeVisible();
    await checkA11y();
    await page.getByRole('button', { name: 'Stop listening' }).click();
    await expect(results.getByRole('button', { name: 'Copy text' })).toBeVisible();

    // The gateway writes the row once the session is closed on both sides,
    // which can be just after the page has moved on.
    await expect(async () => {
      await page.goto(`${GATEWAY}/activity`);
      await expect(page.getByText('Live', { exact: true }).first()).toBeVisible({ timeout: 1_000 });
    }).toPass({ timeout: 10_000 });
  });

  // Browsers differ in whether `connect-src 'self'` covers a WebSocket.
  test('the policy of the page lets it open its own WebSocket', async ({ page }) => {
    await page.goto(`${GATEWAY}/listen`);
    const said = await page.evaluate(
      () =>
        new Promise<string>((resolve) => {
          const { host } = window.location;
          const path = '/admin/api/playground/realtime?intent=transcription';
          const socket = new WebSocket(`ws://${host}${path}`);
          socket.onmessage = (message: MessageEvent<string>) => {
            socket.close();
            resolve(message.data);
          };
          socket.onerror = () => resolve('refused');
        }),
    );
    expect(said).toContain('session.created');
  });
});

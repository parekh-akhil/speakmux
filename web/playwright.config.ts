import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';
import { ADMIN_PASSWORD, SIGNED_IN } from './e2e/admin';

/**
 * End-to-end tests: the real gateway binary, with the web page built into
 * it, in front of a fake provider (e2e/fake-provider.mjs), so no test needs a
 * key or calls a real service. Build first: `npm run build`, then
 * `cargo build --release -p speakmux --features fake-addresses` at the
 * root. SPEAKMUX_BIN names
 * another binary.
 *
 * The gateway starts with a fresh store and a known admin password; the
 * `admin-session` project signs in once and the others start from its
 * cookie. A second gateway (port 18082) runs from a copy of the same
 * settings in `e2e/settings/`, for the journey that changes them, so that
 * no other test sees its changes. A third gateway (port 18083) runs
 * `e2e/services.toml`, with Deepgram and Gemini sent to the fake provider:
 * it needs a binary built with the `fake-addresses` feature,
 * `cargo build --release -p speakmux --features fake-addresses`.
 */
const bin = process.env.SPEAKMUX_BIN ?? '../target/release/speakmux';

/** Chromium plays a sentence once as the microphone and grants it without asking. */
const SENTENCE = fileURLToPath(new URL('../testdata/audio/en-weather.wav', import.meta.url));
const FAKE_MICROPHONE = [
  '--use-fake-ui-for-media-stream',
  '--use-fake-device-for-media-stream',
  `--use-file-for-fake-audio-capture=${SENTENCE}%noloop`,
];

export default defineConfig({
  testDir: './e2e',
  snapshotPathTemplate: '{testDir}/__screenshots__/{testFilePath}/{arg}{ext}',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL: 'http://127.0.0.1:18080',
    trace: 'retain-on-failure',
    // Checks run on the finished page, not halfway through an animation.
    contextOptions: { reducedMotion: 'reduce' },
    screenshot: 'only-on-failure',
  },
  expect: {
    toHaveScreenshot: { maxDiffPixelRatio: 0.01, animations: 'disabled' },
  },
  projects: [
    { name: 'admin-session', testMatch: /auth\.setup\.ts/ },
    ...(
      [
        ['chromium', devices['Desktop Chrome']],
        ['firefox', devices['Desktop Firefox']],
        ['webkit', devices['Desktop Safari']],
        ['phone', devices['Pixel 7']],
      ] as const
    ).map(([name, device]) => ({
      name,
      use: {
        ...device,
        storageState: SIGNED_IN,
        // Chromium's fake microphone, for the recording tests.
        ...(device.defaultBrowserType === 'chromium' && {
          launchOptions: { args: FAKE_MICROPHONE },
        }),
      },
      testIgnore: /visual/,
      dependencies: ['admin-session'],
    })),
    {
      name: 'visual',
      use: { ...devices['Desktop Chrome'], storageState: SIGNED_IN },
      testMatch: /visual/,
      dependencies: ['admin-session'],
    },
  ],
  webServer: [
    {
      command: 'node e2e/fake-provider.mjs 18081',
      port: 18081,
      reuseExistingServer: !process.env.CI,
    },
    {
      command: [
        'rm -f e2e/speakmux.db e2e/speakmux.db-wal e2e/speakmux.db-shm',
        `printf '%s\\n' "$SPEAKMUX_E2E_ADMIN" | ${bin} admin reset-password --config e2e/gateway.toml`,
        `${bin} serve --config e2e/gateway.toml`,
      ].join(' && '),
      url: 'http://127.0.0.1:18080/health',
      env: { SPEAKMUX_E2E_KEY: 'fake', SPEAKMUX_E2E_ADMIN: ADMIN_PASSWORD },
      reuseExistingServer: !process.env.CI,
    },
    {
      command: [
        'rm -rf e2e/settings',
        'mkdir -p e2e/settings',
        'sed -e s/18080/18082/ e2e/gateway.toml > e2e/settings/config.toml',
        `printf '%s\\n' "$SPEAKMUX_E2E_ADMIN" | ${bin} admin reset-password --config e2e/settings/config.toml`,
        `${bin} serve --config e2e/settings/config.toml`,
      ].join(' && '),
      url: 'http://127.0.0.1:18082/health',
      env: { SPEAKMUX_E2E_KEY: 'fake', SPEAKMUX_E2E_ADMIN: ADMIN_PASSWORD },
      reuseExistingServer: !process.env.CI,
    },
    {
      command: [
        'rm -rf e2e/services',
        'mkdir -p e2e/services',
        'cp e2e/services.toml e2e/services/config.toml',
        `printf '%s\\n' "$SPEAKMUX_E2E_ADMIN" | ${bin} admin reset-password --config e2e/services/config.toml`,
        `${bin} serve --config e2e/services/config.toml`,
      ].join(' && '),
      url: 'http://127.0.0.1:18083/health',
      env: { SPEAKMUX_E2E_KEY: 'fake', SPEAKMUX_E2E_ADMIN: ADMIN_PASSWORD },
      reuseExistingServer: !process.env.CI,
    },
  ],
});

import { defineConfig, devices } from '@playwright/test';

/**
 * End-to-end tests: the real gateway binary, with the web page built into
 * it, in front of a fake provider (e2e/fake-provider.mjs), so no test needs a
 * key or calls a real service. Build first: `npm run build`, then
 * `cargo build --release -p speakmux` at the root. SPEAKMUX_BIN names
 * another binary.
 */
const bin = process.env.SPEAKMUX_BIN ?? '../target/release/speakmux';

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
    { name: 'chromium', use: { ...devices['Desktop Chrome'] }, testIgnore: /visual/ },
    { name: 'firefox', use: { ...devices['Desktop Firefox'] }, testIgnore: /visual/ },
    { name: 'webkit', use: { ...devices['Desktop Safari'] }, testIgnore: /visual/ },
    { name: 'phone', use: { ...devices['Pixel 7'] }, testIgnore: /visual/ },
    { name: 'visual', use: { ...devices['Desktop Chrome'] }, testMatch: /visual/ },
  ],
  webServer: [
    {
      command: 'node e2e/fake-provider.mjs 18081',
      port: 18081,
      reuseExistingServer: !process.env.CI,
    },
    {
      command: `${bin} serve --config e2e/gateway.toml`,
      url: 'http://127.0.0.1:18080/health',
      env: { SPEAKMUX_E2E_KEY: 'fake' },
      reuseExistingServer: !process.env.CI,
    },
  ],
});

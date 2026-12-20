import { defineConfig, devices } from '@playwright/test';

/**
 * Runs axe on every Storybook story in light and dark, so each building
 * block is checked on its own, including states the pages rarely show.
 * Build Storybook first: `npm run build-storybook`.
 */
export default defineConfig({
  testDir: './e2e-stories',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL: 'http://127.0.0.1:6007',
    contextOptions: { reducedMotion: 'reduce' },
    ...devices['Desktop Chrome'],
  },
  webServer: {
    command: 'npx vite preview --outDir storybook-static --host 127.0.0.1 --port 6007 --strictPort',
    url: 'http://127.0.0.1:6007/iframe.html',
    reuseExistingServer: !process.env.CI,
  },
});

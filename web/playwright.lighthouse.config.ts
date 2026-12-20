import { defineConfig } from '@playwright/test';
import base from './playwright.config';

/**
 * Lighthouse on every page (e2e/lighthouse.ts), against the same gateways
 * as the other browser tests but alone, so nothing else competes for the
 * machine while a page is measured.
 */
export default defineConfig({
  ...base,
  fullyParallel: false,
  workers: 1,
  retries: 0,
  projects: [{ name: 'lighthouse', testMatch: /lighthouse\.ts$/ }],
});

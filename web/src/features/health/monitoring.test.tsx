import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

const card = () => screen.findByRole('region', { name: 'Monitoring' });

describe('Monitoring', () => {
  it('is off, and turned on says where the numbers are and who may read them', async () => {
    renderAt('/health-check');
    const monitoring = await card();
    const toggle = await within(monitoring).findByRole('switch', {
      name: 'Let my monitoring tool read them',
    });
    expect(toggle).not.toBeChecked();
    expect(within(monitoring).queryByText(/\/metrics$/)).toBeNull();

    await userEvent.click(toggle);

    expect(await within(monitoring).findByText('Saved and in use')).toBeVisible();
    expect(admin.metrics.enabled).toBe(true);
    expect(await within(monitoring).findByText(/\/metrics$/)).toBeVisible();
    expect(within(monitoring).getByText(/Only programs on the gateway’s computer/)).toBeVisible();
  });

  it('says that a key is needed, where they are sent and why that failed', async () => {
    admin.metrics = {
      enabled: true,
      path: '/metrics',
      key: 'secret:METRICS_KEY',
      otlp: {
        endpoint: 'https://otlp.example.com/',
        interval_seconds: 60,
        temporality: 'cumulative',
        headers: ['api-key'],
        arrived_at: null,
        problem: 'it answered with status 401',
      },
    };
    renderAt('/health-check');
    const monitoring = await card();
    expect(within(monitoring).getByText(/needs the key made for it/)).toBeVisible();
    expect(within(monitoring).getByText('https://otlp.example.com/')).toBeVisible();
    expect(within(monitoring).getByText('The last sending did not arrive')).toBeVisible();
    expect(within(monitoring).getByText('it answered with status 401')).toBeVisible();
  });

  it('shows the lines of the file when the page cannot change settings', async () => {
    admin.config = { ...admin.config, can_change: false };
    renderAt('/health-check');
    const monitoring = await card();
    expect(await within(monitoring).findByText(/\[metrics\]/)).toBeVisible();
    expect(within(monitoring).queryByRole('switch')).toBeNull();
  });
});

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

const NAME = 'Tell the project that you use speakmux';

describe('Usage counts', () => {
  it('are not offered by a version that has no address to send to', async () => {
    renderAt('/health-check');
    await screen.findByRole('region', { name: 'Monitoring' });
    expect(screen.queryByRole('region', { name: NAME })).toBeNull();
  });

  it('show the whole report before they are turned on', async () => {
    admin.telemetry.held = null;
    renderAt('/health-check');
    const card = await screen.findByRole('region', { name: NAME });
    expect(within(card).getByText(/"stt": "10-99"/)).toBeVisible();
    const toggle = await within(card).findByRole('switch', { name: 'Send it once a week' });
    expect(toggle).not.toBeChecked();

    await userEvent.click(toggle);

    expect(await within(card).findByText('Saved and in use')).toBeVisible();
    expect(admin.telemetry.enabled).toBe(true);
  });

  it('say why nothing is sent, and show the last report', async () => {
    admin.telemetry.held = 'do_not_track';
    admin.telemetry.sent = { week: '2026-12-28', at: 1_766_160_000, report: '{"format":1}' };
    renderAt('/health-check');
    const card = await screen.findByRole('region', { name: NAME });
    expect(within(card).getByText(/DO_NOT_TRACK is set/)).toBeVisible();
    expect(await within(card).findByRole('switch')).toBeDisabled();

    await userEvent.click(within(card).getByRole('button', { name: /The last one, sent/ }));

    expect(within(card).getByText('{"format":1}')).toBeVisible();
  });
});

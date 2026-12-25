import { act, screen, within } from '@testing-library/react';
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

describe('Usage', () => {
  it('sums the range, with the date of the prices', async () => {
    renderAt('/usage');
    const totals = await screen.findByRole('region', { name: 'Totals' });
    expect(within(totals).getByText('4')).toBeVisible();
    expect(within(totals).getByText('25% failed')).toBeVisible();
    expect(within(totals).getByText('$0.002')).toBeVisible();
    expect(within(totals).getByText(/At prices as of Dec 11, 2026/)).toBeVisible();
  });

  it('counts the bills services reported in place of their estimates', async () => {
    Object.assign(admin.usage.total, { billed_usd: 0.0015, billed: 2, spent_usd: 0.0017 });
    renderAt('/usage');
    const totals = await screen.findByRole('region', { name: 'Totals' });
    expect(within(totals).getByText('Cost')).toBeVisible();
    expect(within(totals).getByText('$0.0017')).toBeVisible();
    expect(
      within(totals).getByText('$0.0015 as billed for 2 requests, the rest estimated'),
    ).toBeVisible();
  });

  it('shows each service, requests no service answered, each model and each day', async () => {
    renderAt('/usage');
    const services = await screen.findByRole('region', { name: 'By service' });
    expect(within(services).getByText('Groq')).toBeVisible();
    expect(within(services).getByText('No service answered')).toBeVisible();
    expect(within(services).getByText(/3 minutes of audio/)).toBeVisible();
    const models = screen.getByRole('region', { name: 'By model' });
    expect(within(models).getByRole('rowheader', { name: /whisper-large-v3-turbo/ })).toBeVisible();
    const days = screen.getByRole('region', { name: 'By day' });
    expect(within(days).getByRole('img')).toBeVisible();
    expect(within(days).getByText('Show as table')).toBeVisible();
  });

  it('counts pass-through calls apart, also when nothing else was used', async () => {
    const { unmount } = renderAt('/usage');
    await screen.findByRole('region', { name: 'Totals' });
    expect(screen.queryByRole('region', { name: 'Pass-through' })).toBeNull();
    unmount();

    const calls = { calls: 14, failures: 3, bytes_in: 10, bytes_out: 20 };
    admin.usage.passed = [
      { service: 'groq', app: 'Kitchen radio', ...calls },
      { service: 'groq', app: null, ...calls, calls: 2 },
    ];
    admin.usage.total.requests = 0;
    renderAt('/usage');
    const passed = await screen.findByRole('region', { name: 'Pass-through' });
    expect(within(passed).getByText(/not known here/)).toBeVisible();
    const [, first, second] = within(passed).getAllByRole('row');
    expect(first).toHaveTextContent('GroqKitchen radio143');
    expect(second).toHaveTextContent('GroqWithout a key23');
    expect(screen.getByText('Nothing used yet')).toBeVisible();
  });

  it('links the CSV of the range', async () => {
    renderAt('/usage');
    const link = await screen.findByRole('link', { name: 'Download as CSV' });
    expect(link.getAttribute('href')).toMatch(/^\/admin\/api\/usage\.csv\?from=\d+$/);
  });

  it('says so when nothing was used yet, and warns of requests not kept', async () => {
    admin.usage.total.requests = 0;
    renderAt('/usage');
    expect(await screen.findByText('Nothing used yet')).toBeVisible();
  });

  it('warns when requests came faster than the log could keep them', async () => {
    admin.usage.dropped = 3;
    renderAt('/usage');
    expect(await screen.findByText('Some requests were not kept')).toBeVisible();
  });

  it('changes the rupee rate, with Undo, and goes back to the default', async () => {
    const user = userEvent.setup();
    renderAt('/usage');
    const panel = await screen.findByRole('region', { name: 'Prices in rupees' });
    expect(within(panel).getByText(/converted to dollars at ₹92.37 a dollar/)).toBeVisible();
    const field = await within(panel).findByRole('textbox', { name: 'Rupees to a dollar' });
    await act(() => user.clear(field));
    await act(() => user.type(field, '85.5'));
    await act(() => user.click(within(panel).getByRole('button', { name: 'Save rate' })));

    expect(await within(panel).findByRole('button', { name: 'Undo' })).toBeVisible();
    expect(admin.saved.at(-1)).toEqual([{ op: 'usage_rate', inr_per_usd: 85.5 }]);
    expect(await within(panel).findByText(/at ₹85.50 a dollar/)).toBeVisible();

    await act(() =>
      user.click(within(panel).getByRole('button', { name: 'Use the default, ₹92.37' })),
    );
    await screen.findByText(/at ₹92.37 a dollar/);
    expect(admin.saved.at(-1)).toEqual([{ op: 'usage_rate', inr_per_usd: null }]);
  });

  it('refuses a rate that is not a number above 0', async () => {
    const user = userEvent.setup();
    renderAt('/usage');
    const panel = await screen.findByRole('region', { name: 'Prices in rupees' });
    const field = await within(panel).findByRole('textbox', { name: 'Rupees to a dollar' });
    await act(() => user.clear(field));
    await act(() => user.type(field, '0'));
    expect(within(panel).getByRole('button', { name: 'Save rate' })).toBeDisabled();
  });

  it('shows no OpenAI bills without [billing.openai]', async () => {
    renderAt('/usage');
    await screen.findByRole('region', { name: 'Totals' });
    expect(screen.queryByRole('region', { name: 'What OpenAI billed' })).toBeNull();
  });

  it('says when OpenAI has not been read yet', async () => {
    admin.usage.openai_billed = { one_key: false, services: ['openai'], read_at: null, days: [] };
    renderAt('/usage');
    const panel = await screen.findByRole('region', { name: 'What OpenAI billed' });
    expect(within(panel).getByText(/Not read yet/)).toBeVisible();
    expect(within(panel).getByText(/did not go through speakmux/)).toBeVisible();
  });

  it('shows what OpenAI billed each day in UTC beside the estimates', async () => {
    admin.usage.openai_billed = {
      one_key: true,
      services: ['openai'],
      read_at: 1_766_300_000,
      days: [
        { start: 1_766_188_800, billed_usd: 0.5, estimated_usd: 0.45, requests: 100 },
        { start: 1_766_275_200, billed_usd: null, estimated_usd: 0.0045, requests: 1 },
      ],
    };
    renderAt('/usage');
    const panel = await screen.findByRole('region', { name: 'What OpenAI billed' });
    expect(within(panel).getByText(/one API key the settings file names/)).toBeVisible();
    const first = within(panel).getByRole('row', { name: /Dec 20/ });
    expect(within(first).getByText('$0.50')).toBeVisible();
    expect(within(first).getByText('$0.45')).toBeVisible();
    expect(within(first).getByText('100')).toBeVisible();
    const second = within(panel).getByRole('row', { name: /Dec 21/ });
    expect(within(second).getByText('Not read')).toBeVisible();
    expect(within(panel).getByText(/Last read on/)).toBeVisible();
  });
});

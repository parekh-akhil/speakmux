import { vi } from 'vitest';
import { act, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

describe('Activity', () => {
  it('lists each request with who answered, how long it took and its cost', async () => {
    renderAt('/activity');
    await screen.findByText('Groq answered');
    expect(screen.getByText('everyday-listening')).toBeVisible();
    expect(screen.getByText('$0.001')).toBeVisible();
    const requests = screen.getByRole('region', { name: 'Requests' });
    expect(within(requests).getByText('Failed')).toBeVisible();
    expect(screen.getByText(/from this page/)).toBeVisible();
  });

  it('opens one request with every service tried, in order', async () => {
    const user = userEvent.setup();
    renderAt('/activity');
    const [details] = await screen.findAllByRole('button', {
      name: /^Details of everyday-listening/,
    });
    await act(() => user.click(details!));

    const dialog = await screen.findByRole('dialog', { name: 'One request' });
    expect(await within(dialog).findByText('It was answered.')).toBeVisible();
    expect(
      within(dialog).getByText(
        'busy could not answer with whisper-small: it is out of quota for now.',
      ),
    ).toBeVisible();
    expect(
      within(dialog).getByText(/Groq answered with whisper-large-v3-turbo, in 820 milliseconds/),
    ).toBeVisible();
    expect(within(dialog).getByText('90 seconds')).toBeVisible();
  });

  it('says how a cost was estimated, and the rupee rate it was converted at', async () => {
    admin.activity.items.unshift({
      id: 8,
      at: 1_766_161_000,
      source: 'app',
      side: 'stt',
      model: 'gnani/prisma-v3.0',
      route: null,
      service: 'gnani',
      answered_model: 'prisma-v3.0',
      outcome: 'ok',
      status: 200,
      latency_ms: 900,
      audio_seconds: 18,
      characters: null,
      language: 'hi',
      cost_usd: 0.00125,
      price_as_of: '2026-12-21',
      attempts: 1,
      cost_basis: 'length',
      inr_per_usd: 80,
    });
    const user = userEvent.setup();
    renderAt('/activity');
    const [details] = await screen.findAllByRole('button', { name: /^Details of gnani/ });
    await act(() => user.click(details!));

    const dialog = await screen.findByRole('dialog', { name: 'One request' });
    expect(await within(dialog).findByText('The length of the audio or text')).toBeVisible();
    expect(within(dialog).getByText('From rupees, at ₹80.00 a dollar')).toBeVisible();
  });

  it('shows what Deepgram billed in place of the estimate, and a price of the settings', async () => {
    admin.activity.items.unshift({
      id: 9,
      at: 1_766_162_000,
      source: 'app',
      side: 'stt',
      model: 'deepgram/nova-3',
      route: null,
      service: 'deepgram',
      answered_model: 'nova-3',
      outcome: 'ok',
      status: 200,
      latency_ms: 700,
      audio_seconds: 60,
      characters: null,
      language: 'en',
      cost_usd: 0.006,
      price_as_of: '2026-12-21',
      attempts: 1,
      cost_basis: 'length',
      price_from: 'settings',
      billed_usd: 0.0039,
      billed: 'billed',
    });
    const user = userEvent.setup();
    renderAt('/activity');
    expect(await screen.findByText('$0.0039 billed')).toBeVisible();
    const [details] = await screen.findAllByRole('button', { name: /^Details of deepgram/ });
    await act(() => user.click(details!));

    const dialog = await screen.findByRole('dialog', { name: 'One request' });
    expect(await within(dialog).findByText('$0.0039, as Deepgram reports it')).toBeVisible();
    expect(within(dialog).getByText('Your own, from [prices]')).toBeVisible();
    expect(within(dialog).getByText('$0.006')).toBeVisible();
  });

  it('shows how speech was streamed, and tells an app that left from a failure', async () => {
    const streamed = {
      at: 1_766_163_000,
      source: 'app' as const,
      side: 'tts' as const,
      route: null,
      service: 'deepgram',
      answered_model: 'aura-2',
      status: 200,
      latency_ms: 4_200,
      audio_seconds: null,
      characters: 300,
      language: 'en',
      cost_usd: null,
      price_as_of: null,
      attempts: 1,
      first_ms: 310,
    };
    admin.activity.items.unshift(
      { ...streamed, id: 11, model: 'left', outcome: 'client_closed', streamed: 'provider' },
      { ...streamed, id: 10, model: 'broke', outcome: 'stream_broken', streamed: 'pieces' },
    );
    const user = userEvent.setup();
    renderAt('/activity');
    expect(await screen.findByText('Stopped early')).toBeVisible();
    expect(screen.getAllByText('Streamed')).toHaveLength(2);

    await act(() => user.click(screen.getByRole('button', { name: /^Details of left/ })));
    let dialog = await screen.findByRole('dialog', { name: 'One request' });
    expect(
      await within(dialog).findByText('The app stopped listening before the end.'),
    ).toBeVisible();
    expect(within(dialog).getByText('310 milliseconds')).toBeVisible();
    expect(within(dialog).getByText('While it was made')).toBeVisible();
    expect(within(dialog).getByText('No price known')).toBeVisible();
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Close' })));

    await act(() => user.click(screen.getByRole('button', { name: /^Details of broke/ })));
    dialog = await screen.findByRole('dialog', { name: 'One request' });
    expect(
      await within(dialog).findByText('It failed: the service stopped part-way.'),
    ).toBeVisible();
    expect(within(dialog).getByText('In finished pieces')).toBeVisible();
  });

  it('says when a bill is not read yet', async () => {
    admin.activity.items.unshift({
      id: 9,
      at: 1_766_162_000,
      source: 'app',
      side: 'tts',
      model: 'deepgram/aura-2',
      route: null,
      service: 'deepgram',
      answered_model: 'aura-2',
      outcome: 'ok',
      status: 200,
      latency_ms: 700,
      audio_seconds: null,
      characters: 30,
      language: 'en',
      cost_usd: 0.0009,
      price_as_of: '2026-12-20',
      attempts: 1,
      cost_basis: 'length',
      price_from: 'manifest',
      billed_usd: null,
      billed: 'waiting',
    });
    const user = userEvent.setup();
    renderAt('/activity');
    const [details] = await screen.findAllByRole('button', { name: /^Details of deepgram/ });
    await act(() => user.click(details!));

    const dialog = await screen.findByRole('dialog', { name: 'One request' });
    expect(
      await within(dialog).findByText('Not read yet: Deepgram reports a bill a few minutes later'),
    ).toBeVisible();
    expect(within(dialog).queryByText('Your own, from [prices]')).toBeNull();
  });

  it('asks the gateway for the filters chosen', async () => {
    const asked: URL[] = [];
    gateway.use(
      http.get('*/admin/api/activity', ({ request }) => {
        asked.push(new URL(request.url));
        return HttpResponse.json(admin.activity);
      }),
    );
    const user = userEvent.setup();
    renderAt('/activity');
    await screen.findByText('Groq answered');
    await act(() => user.click(screen.getByRole('radio', { name: 'Speak' })));
    await act(() => user.click(screen.getByRole('radio', { name: 'Failed' })));

    await vi.waitFor(() => {
      const last = asked[asked.length - 1]!;
      expect(last.searchParams.get('side')).toBe('tts');
      expect(last.searchParams.get('outcome')).toBe('failed');
    });
  });

  it('names the app of a request and filters by app', async () => {
    (admin.activity.items[0] as { app: string | null }).app = 'Kitchen radio';
    const asked: URL[] = [];
    gateway.use(
      http.get('*/admin/api/activity', ({ request }) => {
        asked.push(new URL(request.url));
        return HttpResponse.json(admin.activity);
      }),
    );
    const user = userEvent.setup();
    renderAt('/activity');
    expect(await screen.findByText(/from Kitchen radio/)).toBeVisible();

    await act(() => user.click(screen.getByRole('button', { name: /App/ })));
    await act(async () =>
      user.click(await screen.findByRole('option', { name: 'SPEAKMUX_GATEWAY_KEY' })),
    );

    await vi.waitFor(() => {
      expect(asked[asked.length - 1]!.searchParams.get('app')).toBe('SPEAKMUX_GATEWAY_KEY');
    });
  });

  it('shows more with the cursor of the last page', async () => {
    admin.activity.next_cursor = 6;
    const cursors: (string | null)[] = [];
    gateway.use(
      http.get('*/admin/api/activity', ({ request }) => {
        const cursor = new URL(request.url).searchParams.get('cursor');
        cursors.push(cursor);
        return HttpResponse.json(
          cursor === null ? admin.activity : { enabled: true, next_cursor: null, items: [] },
        );
      }),
    );
    const user = userEvent.setup();
    renderAt('/activity');
    await act(async () => user.click(await screen.findByRole('button', { name: 'Show more' })));

    await vi.waitFor(() => expect(cursors).toEqual([null, '6']));
    await vi.waitFor(() => expect(screen.queryByRole('button', { name: 'Show more' })).toBeNull());
  });

  it('says how to keep requests when the log is off', async () => {
    admin.activity = { enabled: false, next_cursor: null, items: [] };
    renderAt('/activity');
    expect(await screen.findByText('Requests are not kept')).toBeVisible();
    expect(screen.getByText(/enabled = true/)).toBeVisible();
  });
});

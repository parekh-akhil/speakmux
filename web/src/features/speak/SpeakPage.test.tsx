import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { gateway } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => gateway.resetHandlers());
afterAll(() => gateway.close());

describe('Speak', () => {
  it('speaks the sample text through the first route and says what happened', async () => {
    const user = userEvent.setup();
    renderAt('/speak');

    await screen.findByRole('heading', { level: 1, name: 'Speak' });
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Voice/ })).toHaveTextContent('Troy'),
    );
    await user.click(screen.getByRole('button', { name: 'Speak it' }));

    const results = await screen.findByRole('region', { name: 'Results' });
    await within(results).findByRole('button', { name: 'Play speech from Groq' });
    expect(
      within(results).getByText(
        /Deepgram could not answer with aura-2: it is out of quota for now/,
      ),
    ).toBeVisible();
    expect(
      within(results).getByText(
        /Groq answered with canopylabs\/orpheus-v1-english, in 840 milliseconds/,
      ),
    ).toBeVisible();
    expect(within(results).getByText('0:01')).toBeVisible();
  });

  it('asks for a gateway key when the gateway needs one, and keeps it only in memory', async () => {
    gateway.use(
      http.get('*/v1/models', ({ request }) =>
        request.headers.get('authorization') === 'Bearer zq-key'
          ? HttpResponse.json({ object: 'list', data: [] })
          : HttpResponse.json(
              {
                error: {
                  message: 'no key',
                  type: 'authentication_error',
                  param: null,
                  code: 'invalid_api_key',
                },
              },
              { status: 401 },
            ),
      ),
    );
    const user = userEvent.setup();
    renderAt('/speak');

    await screen.findByRole('heading', { name: 'This gateway needs a key' });
    await user.type(screen.getByLabelText(/Gateway key/), 'zq-key');
    await act(() => user.click(screen.getByRole('button', { name: 'Use this key' })));

    await screen.findByText('No voice is set up yet');
    expect(JSON.stringify(window.localStorage)).not.toContain('zq-key');
    expect(JSON.stringify(window.sessionStorage)).not.toContain('zq-key');
    expect(document.cookie).not.toContain('zq-key');
  });

  it('shows the gateway error in plain words', async () => {
    gateway.use(
      http.post('*/v1/audio/speech', () =>
        HttpResponse.json(
          { error: { message: 'busy', type: 'api_error', param: null, code: 'chain_exhausted' } },
          {
            status: 503,
            headers: {
              'x-speakmux-attempts': 'groq/canopylabs/orpheus-v1-english provider_error x2',
            },
          },
        ),
      ),
    );
    const user = userEvent.setup();
    renderAt('/speak');
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Voice/ })).toHaveTextContent('Troy'),
    );
    await user.click(screen.getByRole('button', { name: 'Speak it' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'no service of the route could answer',
    );
    expect(
      screen.getByText(
        /Groq could not answer with canopylabs\/orpheus-v1-english: it had a problem of its own. \(2 tries\)/,
      ),
    ).toBeVisible();
  });
});

import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { delay, http, HttpResponse } from 'msw';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { encodeWav } from '../../audio/wav';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { localModels, resetLocalModels } from '../../test/localModels';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
  resetLocalModels();
});
afterAll(() => gateway.close());

// The route has no voice of its own, unless a test gives it one.
beforeEach(() => {
  admin.routes[1]!.default_voice = null;
});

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

  it('rates a result in this browser only, and shows the average beside the voice', async () => {
    window.localStorage.removeItem('speakmux.ratings');
    const user = userEvent.setup();
    renderAt('/speak');
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Voice/ })).toHaveTextContent('Troy'),
    );
    await user.click(screen.getByRole('button', { name: 'Speak it' }));
    const results = await screen.findByRole('region', { name: 'Results' });
    await within(results).findByRole('button', { name: 'Play speech from Groq' });

    await user.click(within(results).getByRole('radio', { name: '4 stars' }));

    expect(within(results).getByText('Rated 4 of 5. Kept in this browser only.')).toBeVisible();
    expect(within(results).getByRole('radio', { name: '2 stars' })).toBeDisabled();
    const kept = JSON.parse(window.localStorage.getItem('speakmux.ratings') ?? '[]') as unknown[];
    expect(kept).toHaveLength(1);
    expect(kept[0]).toMatchObject({
      voice: 'troy',
      answered: 'groq/canopylabs/orpheus-v1-english',
      stars: 4,
    });
    expect(JSON.stringify(kept)).not.toMatch(/speak/i);
    await user.click(screen.getByRole('button', { name: /Voice/ }));
    expect(await screen.findByText(/rated 4\.0 of 5 once/)).toBeVisible();
    window.localStorage.removeItem('speakmux.ratings');
  });

  it('calls the playground as the signed-in admin, with no gateway key', async () => {
    const seen: Headers[] = [];
    gateway.use(
      http.post('*/admin/api/playground/speech', ({ request }) => {
        seen.push(request.headers);
        return new HttpResponse(new Uint8Array(44), { headers: { 'content-type': 'audio/wav' } });
      }),
    );
    const user = userEvent.setup();
    renderAt('/speak');
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Voice/ })).toHaveTextContent('Troy'),
    );
    await user.click(screen.getByRole('button', { name: 'Speak it' }));

    await waitFor(() => expect(seen).toHaveLength(1));
    expect(seen[0]?.get('x-speakmux-request')).toBe('1');
    expect(seen[0]?.get('authorization')).toBeNull();
  });

  it('shows the gateway error in plain words', async () => {
    gateway.use(
      http.post('*/admin/api/playground/speech', () =>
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

  it('offers voice names first, only the file types the route makes, and says the language', async () => {
    admin.routes[1]!.formats = ['wav', 'mp3'];
    gateway.use(
      http.get('*/admin/api/playground/voices', () =>
        HttpResponse.json({
          object: 'list',
          data: [
            {
              target: 'groq/canopylabs/orpheus-v1-english',
              voices: [{ id: 'troy', name: 'Troy', languages: ['en'] }],
            },
          ],
          aliases: ['narrator'],
        }),
      ),
      http.post(
        '*/admin/api/playground/speech',
        () =>
          new HttpResponse(encodeWav(new Float32Array(24_000), 24_000), {
            headers: {
              'content-type': 'audio/wav',
              'x-speakmux-provider': 'groq',
              'x-speakmux-language': 'hi',
            },
          }),
      ),
    );
    const user = userEvent.setup();
    renderAt('/speak');
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Voice/ })).toHaveTextContent('Narrator'),
    );
    await user.click(screen.getByRole('button', { name: /Voice/ }));
    const voices = screen.getAllByRole('option').map((option) => option.textContent);
    expect(voices[0]).toMatch(/^Narrator/);
    expect(voices[1]).toMatch(/^Troy/);
    await user.keyboard('{Escape}');

    await user.click(screen.getByRole('button', { name: 'More options' }));
    await user.click(screen.getByRole('button', { name: /File type/ }));
    expect(screen.getAllByRole('option').map((option) => option.textContent)).toEqual([
      'WAV (works with every service)',
      'MP3',
    ]);
    await user.keyboard('{Escape}');

    await user.click(screen.getByRole('button', { name: 'Speak it' }));
    const results = await screen.findByRole('region', { name: 'Results' });
    expect(
      await within(results).findByText(
        "Spoken as Hindi, found from the text or the route's default.",
      ),
    ).toBeVisible();
  });

  /** What the page sends to speak, and an answer to it. */
  function hear() {
    const sent: { model: string; voice: string }[] = [];
    gateway.use(
      http.post('*/admin/api/playground/speech', async ({ request }) => {
        const { model, voice } = (await request.json()) as { model: string; voice: string };
        sent.push({ model, voice });
        return new HttpResponse(new Uint8Array(44), { headers: { 'content-type': 'audio/wav' } });
      }),
    );
    return sent;
  }

  it("starts on the route's own voice, and lets another be chosen", async () => {
    admin.routes[1]!.default_voice = 'hannah';
    // The routes come after the voices, so the first of the list must wait.
    gateway.use(
      http.get('*/admin/api/routes', async () => {
        await delay(150);
        return HttpResponse.json(admin.routes);
      }),
    );
    const sent = hear();
    const user = userEvent.setup();
    renderAt('/speak');
    const voice = await screen.findByRole('button', { name: /Voice/ });
    await waitFor(() => expect(voice).toHaveTextContent('Hannah'));
    await user.click(screen.getByRole('button', { name: 'Speak it' }));
    await waitFor(() => expect(sent).toHaveLength(1));

    await user.click(voice);
    await user.click(await screen.findByRole('option', { name: /Troy/ }));
    expect(voice).toHaveTextContent('Troy');
    await user.click(screen.getByRole('button', { name: 'Speak it' }));
    await waitFor(() => expect(sent).toHaveLength(2));

    expect(sent.map((one) => one.voice)).toEqual(['hannah', 'troy']);
  });

  it("changes to the next route's own voice, also one that no service lists", async () => {
    const [, speech] = admin.routes;
    admin.routes.push({ ...speech!, name: 'second', default_voice: 'my-cloned-voice' });
    const route = (id: string) => ({ id, owned_by: 'speakmux', speakmux: { kinds: ['tts'] } });
    gateway.use(
      http.get('*/admin/api/playground/models', () =>
        HttpResponse.json({ object: 'list', data: ['everyday-voice', 'second'].map(route) }),
      ),
    );
    const user = userEvent.setup();
    renderAt('/speak');
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Voice/ })).toHaveTextContent('Troy'),
    );

    await user.click(screen.getByRole('button', { name: /Route or service/ }));
    await user.click(await screen.findByRole('option', { name: /^second/ }));

    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Voice/ })).toHaveTextContent('my-cloned-voice'),
    );
  });

  it('says what to do when no model of this computer is downloaded', async () => {
    const service = admin.services[0]!;
    admin.services = [
      {
        ...service,
        name: 'local',
        kind: 'local',
        keys: [],
        models: [{ ...service.models[1]!, id: 'supertonic-3' }],
      },
    ];
    for (const model of localModels.list.models) model.state = 'absent';
    const model = {
      id: 'local/supertonic-3',
      owned_by: 'local',
      speakmux: { kinds: ['tts'] },
    };
    gateway.use(
      http.get('*/admin/api/playground/models', () =>
        HttpResponse.json({ object: 'list', data: [model] }),
      ),
    );
    renderAt('/speak');

    expect(await screen.findByText('No voice is set up yet')).toBeVisible();
    expect(screen.getByText(/download a model for this computer there/)).toBeVisible();
  });
});

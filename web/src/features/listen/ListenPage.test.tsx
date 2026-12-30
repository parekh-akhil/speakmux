import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { transcribe } from '../../api/gateway';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { localModels, resetLocalModels } from '../../test/localModels';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
  resetLocalModels();
  vi.restoreAllMocks();
});
afterAll(() => gateway.close());

describe('Listen', () => {
  it('asks for a recording before it sends anything', async () => {
    const user = userEvent.setup();
    renderAt('/listen');
    await screen.findByRole('heading', { level: 1, name: 'Listen' });
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Route or service/ })).toHaveTextContent(
        'everyday-listening',
      ),
    );

    await user.click(screen.getByRole('button', { name: 'Get the words' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('Add a recording first');
  });

  it('transcribes a chosen file and gives the language in words and the error rate', async () => {
    const user = userEvent.setup();
    renderAt('/listen');
    await screen.findByRole('heading', { level: 1, name: 'Listen' });

    const file = new File([new Uint8Array([1, 2, 3])], 'clip.mp3', { type: 'audio/mpeg' });
    const input = document.querySelector('input[type="file"]');
    expect(input).not.toBeNull();
    await user.upload(input as HTMLInputElement, file);
    await screen.findByText('clip.mp3');
    await user.click(screen.getByRole('button', { name: 'Check how accurate it was' }));
    await user.type(
      screen.getByLabelText('What was really said'),
      'What is the weather in Delhi today',
    );
    await user.click(screen.getByRole('button', { name: 'Get the words' }));

    const results = await screen.findByRole('region', { name: 'Results' });
    expect(
      await within(results).findByText('What is the weather in Mumbai today?'),
    ).toHaveAttribute('lang', 'en');
    expect(within(results).getByText(/Language: English\./)).toBeVisible();
    expect(within(results).getByText(/Word error rate 14%: 1 of 7 words differ/)).toBeVisible();
  });

  it('does not offer a model that only hears live speech', async () => {
    const listening = admin.services[0]?.models[0];
    expect(listening?.side).toBe('stt');
    if (listening) listening.clips = false;
    const user = userEvent.setup();
    renderAt('/listen');

    const choice = await screen.findByRole('button', { name: /Route or service/ });
    await waitFor(() => expect(choice).toHaveTextContent('everyday-listening'));
    await user.click(choice);

    const names = (await screen.findAllByRole('option')).map((option) => option.textContent);
    expect(names).toHaveLength(1);
    expect(names[0]).toContain('everyday-listening');
  });

  /** The forms the page gives to `fetch` for a transcription; `answer` makes each answer. */
  function hear(answer: (form: FormData) => Response) {
    // Newer versions of Node cannot read a form with a file back from a
    // request in these tests, so it is read before it is sent.
    const sent: FormData[] = [];
    const real = globalThis.fetch;
    vi.spyOn(globalThis, 'fetch').mockImplementation((input, init) => {
      if (!(init?.body instanceof FormData)) return real(input, init);
      sent.push(init.body);
      return Promise.resolve(answer(init.body));
    });
    const asked = () =>
      sent.map((form) => [
        form.get('response_format'),
        form.getAll('timestamp_granularities[]').map(String).join(','),
      ]);
    return { asked };
  }

  const refusal = (message: string, code = 'unsupported_capability') =>
    Response.json(
      { error: { code, message, param: null, type: 'invalid_request_error' } },
      { status: 400 },
    );
  const TEXT_ONLY = 'this provider returns text only, without segments or word timings';

  /** Chooses a recording and asks for its words. */
  async function listen(user: ReturnType<typeof userEvent.setup>) {
    const file = new File([new Uint8Array([1, 2, 3])], 'clip.mp3', { type: 'audio/mpeg' });
    await user.upload(document.querySelector('input[type="file"]') as HTMLInputElement, file);
    await screen.findByText('clip.mp3');
    await user.click(screen.getByRole('button', { name: 'Get the words' }));
    return screen.findByRole('region', { name: 'Results' });
  }

  it('asks each model only for the timings it gives', async () => {
    const { asked } = hear(() =>
      Response.json({ text: 'hello', words: [{ word: 'hello', start: 0, end: 1 }] }),
    );
    const file = new Blob([new Uint8Array([1])]);
    const base = { model: 'a-model', file, fileName: 'a.wav' };
    const wordsAlone = { segments: false, words: true };
    const neither = { segments: false, words: false };

    const plain = await transcribe({ ...base, gives: wordsAlone });
    await transcribe({ ...base, gives: wordsAlone, prompt: 'Mumbai' });
    await transcribe({ ...base, gives: wordsAlone, prompt: 'Mumbai', words: true });
    await transcribe({ ...base, gives: neither });
    await transcribe({ ...base, gives: neither, prompt: 'Mumbai' });
    await transcribe({ ...base, gives: { segments: true, words: false } });
    await transcribe(base);

    expect(asked()).toEqual([
      ['verbose_json', 'word'],
      ['json', ''],
      ['verbose_json', 'word'],
      ['json', ''],
      ['json', ''],
      ['verbose_json', ''],
      ['verbose_json', ''],
    ]);
    expect(plain.words).toEqual([]);
  });

  it('asks a service that refuses details again for the text alone, but not for wished words', async () => {
    const { asked } = hear((form) =>
      form.get('response_format') === 'json'
        ? Response.json({ text: 'hello' })
        : refusal('the provider refused the request as invalid', 'invalid_request'),
    );
    const file = new Blob([new Uint8Array([1])]);
    const base = { model: 'own-server/whisper', file, fileName: 'a.wav' };

    expect((await transcribe(base)).text).toBe('hello');
    await expect(transcribe({ ...base, words: true })).rejects.toThrow('refused');

    expect(asked()).toEqual([
      ['verbose_json', ''],
      ['json', ''],
      ['verbose_json', 'word'],
    ]);
  });

  it('writes down a recording with a model that gives neither segments nor word times', async () => {
    const route = admin.routes[0];
    if (route) Object.assign(route, { segments: false, words: 'none' });
    const { asked } = hear((form) =>
      form.get('response_format') === 'json'
        ? Response.json({ text: 'What is the weather in Mumbai today?' })
        : refusal(TEXT_ONLY),
    );
    const user = userEvent.setup();
    renderAt('/listen');
    await user.click(await screen.findByRole('button', { name: 'More options' }));
    const times = await screen.findByRole('switch', { name: 'Show when each word was said' });
    await waitFor(() => expect(times).toBeDisabled());
    expect(
      screen.getByText(
        'Only the text comes from everyday-listening, without the time of each word.',
      ),
    ).toBeVisible();

    const results = await listen(user);

    expect(await within(results).findByText('What is the weather in Mumbai today?')).toBeVisible();
    expect(asked()).toEqual([['json', '']]);
  });

  it('asks for what the route of the chosen language gives', async () => {
    const route = admin.routes[0];
    const other = structuredClone(route);
    if (!route || !other) throw new Error('no route');
    route.languages = { EN: 'on-this-computer' };
    admin.routes.push({ ...other, name: 'on-this-computer', segments: false, words: 'none' });
    const { asked } = hear(() => Response.json({ text: 'hello' }));
    const user = userEvent.setup();
    renderAt('/listen');
    await user.click(await screen.findByRole('radio', { name: "I'll choose" }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Route or service/ })).toHaveTextContent(
        'everyday-listening',
      ),
    );

    const results = await listen(user);

    expect(await within(results).findByText('hello')).toBeVisible();
    expect(asked()).toEqual([['json', '']]);
  });

  it("shows the gateway's own reason, and no word of a voice", async () => {
    hear(() => refusal('a model on this computer takes no prompt'));
    const user = userEvent.setup();
    renderAt('/listen');
    await screen.findByRole('heading', { level: 1, name: 'Listen' });

    const results = await listen(user);

    const alert = await within(results).findByRole('alert');
    expect(alert).toHaveTextContent('The gateway says it cannot do what the request asks for.');
    expect(alert).toHaveTextContent('Its reason: a model on this computer takes no prompt.');
    expect(alert).not.toHaveTextContent('voice');
  });

  /** A service of this computer with two models that listen, of which one is downloaded. */
  function onThisComputer() {
    const service = admin.services[0]!;
    admin.services.push({
      ...service,
      name: 'local',
      kind: 'local',
      display_name: 'This computer',
      keys: [],
      models: ['whisper-base', 'whisper-turbo'].map((id) => ({ ...service.models[0]!, id })),
    });
    localModels.list.models.push({
      ...localModels.list.models[0]!,
      name: 'whisper-base',
      state: 'ready',
    });
    const model = (id: string) => ({
      id: `local/${id}`,
      owned_by: 'local',
      speakmux: { kinds: ['stt'] },
    });
    gateway.use(
      http.get('*/admin/api/playground/models', () =>
        HttpResponse.json({
          object: 'list',
          data: [
            { id: 'everyday-listening', owned_by: 'speakmux', speakmux: { kinds: ['stt'] } },
            model('whisper-base'),
            model('whisper-turbo'),
          ],
        }),
      ),
    );
  }

  it('leaves out a model of this computer that is not downloaded', async () => {
    onThisComputer();
    const user = userEvent.setup();
    renderAt('/listen');

    const choice = await screen.findByRole('button', { name: /Route or service/ });
    await user.click(choice);

    const names = (await screen.findAllByRole('option')).map((option) => option.textContent);
    expect(names).toHaveLength(2);
    expect(names[1]).toContain('whisper-base');
  });

  it('offers every model when the page cannot read which are downloaded', async () => {
    onThisComputer();
    gateway.use(
      http.get('*/admin/api/local-models', () => new HttpResponse(null, { status: 500 })),
    );
    const user = userEvent.setup();
    renderAt('/listen');

    await user.click(await screen.findByRole('button', { name: /Route or service/ }));

    expect(await screen.findAllByRole('option')).toHaveLength(3);
  });

  it('says that a model is not on this computer, and where to get it', async () => {
    // A route may still name one that was removed.
    hear(() =>
      Response.json(
        {
          error: {
            code: 'provider_error',
            message: 'the model is not on this computer; `speakmux model get` downloads it',
            param: 'model',
            type: 'api_error',
          },
        },
        { status: 502 },
      ),
    );
    const user = userEvent.setup();
    renderAt('/listen');
    await screen.findByRole('heading', { level: 1, name: 'Listen' });

    const results = await listen(user);

    expect(await within(results).findByRole('alert')).toHaveTextContent(
      'The gateway says this model is not on this computer yet; it can be downloaded on Services.',
    );
  });
});

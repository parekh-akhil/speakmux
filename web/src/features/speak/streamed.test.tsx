import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { encodeWav, wavDuration } from '../../audio/wav';
import { FakeAudioContext } from '../../test/audio';
import { gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
beforeEach(() => {
  FakeAudioContext.made = [];
  vi.stubGlobal('AudioContext', FakeAudioContext);
});
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
  vi.unstubAllGlobals();
});
afterAll(() => gateway.close());

/** One second of a WAV file with the placeholder lengths of a stream. */
function streamedWav(): Uint8Array {
  const file = new Uint8Array(encodeWav(new Float32Array(24_000), 24_000));
  file.fill(0xff, 4, 8);
  file.fill(0xff, 40, 44);
  return file;
}

function delta(audio: Uint8Array): string {
  const base64 = btoa(Array.from(audio, (byte) => String.fromCharCode(byte)).join(''));
  return `data: ${JSON.stringify({ type: 'speech.audio.delta', audio: base64 })}\n\n`;
}

const DONE = `data: ${JSON.stringify({ type: 'speech.audio.done', usage: null })}\n\n`;

/** Answers with events a test sends one by one; `bodies` keeps what was asked. */
function streaming() {
  const bodies: Record<string, unknown>[] = [];
  let controller: ReadableStreamDefaultController<Uint8Array> | undefined;
  gateway.use(
    http.post('*/admin/api/playground/speech', async ({ request }) => {
      bodies.push((await request.json()) as Record<string, unknown>);
      const body = new ReadableStream<Uint8Array>({ start: (made) => void (controller = made) });
      return new HttpResponse(body, {
        headers: {
          'content-type': 'text/event-stream',
          'x-speakmux-provider': 'deepgram',
          'x-speakmux-model': 'aura-2',
          'x-speakmux-latency-ms': '310',
          'x-speakmux-attempts': 'deepgram/aura-2 ok',
          'x-speakmux-streamed': 'provider',
        },
      });
    }),
  );
  return {
    bodies,
    send: (text: string) => controller!.enqueue(new TextEncoder().encode(text)),
    end: () => controller!.close(),
  };
}

/** The first test loads the page's code, which takes longer on a busy computer. */
const LOADING = { timeout: 5_000 };

/** Opens Speak, turns the switch on and asks. */
async function speakAsItArrives() {
  const user = userEvent.setup();
  renderAt('/speak');
  await waitFor(
    () => expect(screen.getByRole('button', { name: /Voice/ })).toHaveTextContent('Troy'),
    LOADING,
  );
  await user.click(screen.getByRole('button', { name: 'More options' }));
  await user.click(screen.getByRole('switch', { name: 'Play as it arrives' }));
  await user.click(screen.getByRole('button', { name: 'Speak it' }));
  return user;
}

describe('Speak, playing as it arrives', () => {
  it('plays from the first sound, then gives the whole file and both times', async () => {
    const answer = streaming();
    const made: Blob[] = [];
    vi.spyOn(URL, 'createObjectURL').mockImplementation((blob) => {
      made.push(blob as Blob);
      return 'blob:made';
    });
    await speakAsItArrives();
    await waitFor(() => expect(answer.bodies).toHaveLength(1));
    expect(answer.bodies[0]).toMatchObject({ response_format: 'wav', stream_format: 'sse' });

    const file = streamedWav();
    const first = delta(file.subarray(0, 20_000));
    // An event may be cut anywhere on its way.
    answer.send(first.slice(0, 100));
    answer.send(first.slice(100));

    expect(await screen.findByRole('button', { name: 'Stop the sound' })).toBeVisible();
    expect(screen.getByText('Playing as it arrives…')).toBeVisible();
    expect(screen.getByText(/Deepgram answered with aura-2, in 310 milliseconds/)).toBeVisible();
    const [context] = FakeAudioContext.made;
    expect(context!.sources).toHaveLength(1);

    answer.send(delta(file.subarray(20_000)) + DONE);
    answer.end();
    await waitFor(() => expect(context!.sources).toHaveLength(2));
    await waitFor(() => expect(context!.sources[1]?.onended).not.toBeNull());
    expect(screen.queryByRole('button', { name: /Play speech/ })).toBeNull();
    context!.sources[1]?.onended?.();

    const results = await screen.findByRole('region', { name: 'Results' });
    await within(results).findByRole('button', { name: 'Play speech from Deepgram' });
    expect(within(results).getByText(/^First sound after .*, all of it after .*\.$/)).toBeVisible();
    expect(within(results).getByText('0:01')).toBeVisible();
    const bytes = await made[0]!.arrayBuffer();
    expect(new DataView(bytes).getUint32(40, true)).toBe(48_000);
    expect(wavDuration(bytes)).toBe(1);
  });

  it('gives the rest of the file when the sound is stopped', async () => {
    const answer = streaming();
    const user = await speakAsItArrives();
    await waitFor(() => expect(answer.bodies).toHaveLength(1));
    const file = streamedWav();
    answer.send(delta(file.subarray(0, 10_000)));

    await user.click(await screen.findByRole('button', { name: 'Stop the sound' }));

    expect(FakeAudioContext.made[0]!.state).toBe('closed');
    expect(screen.getByText('Waiting for the rest of it…')).toBeVisible();
    answer.send(delta(file.subarray(10_000)) + DONE);
    answer.end();
    expect(await screen.findByRole('button', { name: 'Play speech from Deepgram' })).toBeVisible();
    expect(screen.getByText('0:01')).toBeVisible();
  });

  it.each([
    [
      'says so',
      `data: ${JSON.stringify({ type: 'error', error: { code: 'provider_error', message: 'm' } })}\n\n`,
    ],
    ['just ends', ''],
  ])('says that the service stopped part-way when the answer %s', async (_how, last) => {
    const answer = streaming();
    await speakAsItArrives();
    await waitFor(() => expect(answer.bodies).toHaveLength(1));
    answer.send(delta(streamedWav().subarray(0, 10_000)) + last);
    answer.end();

    expect(await screen.findByRole('alert')).toHaveTextContent('the service stopped part-way');
    expect(FakeAudioContext.made[0]!.state).toBe('closed');
  });

  it('asks for the whole answer when the gateway streams nothing', async () => {
    const bodies: Record<string, unknown>[] = [];
    gateway.use(
      http.post('*/admin/api/playground/speech', async ({ request }) => {
        const body = (await request.json()) as Record<string, unknown>;
        bodies.push(body);
        if (body.stream_format !== undefined) {
          const error = { message: 'off', param: 'stream_format', code: 'invalid_request' };
          return HttpResponse.json({ error }, { status: 400 });
        }
        return new HttpResponse(encodeWav(new Float32Array(24_000), 24_000), {
          headers: { 'content-type': 'audio/wav', 'x-speakmux-provider': 'groq' },
        });
      }),
    );
    await speakAsItArrives();

    expect(await screen.findByRole('button', { name: 'Play speech from Groq' })).toBeVisible();
    expect(bodies).toHaveLength(2);
    expect(screen.queryByText(/First sound after/)).toBeNull();
  });

  it('is offered for one service at a time and for WAV only', async () => {
    const user = userEvent.setup();
    renderAt('/speak');
    await waitFor(
      () => expect(screen.getByRole('button', { name: /Voice/ })).toHaveTextContent('Troy'),
      LOADING,
    );
    await user.click(screen.getByRole('button', { name: 'More options' }));
    const play = screen.getByRole('switch', { name: 'Play as it arrives' });
    expect(play).toBeEnabled();

    await user.click(screen.getByText('Compare services side by side'));
    expect(play).toBeDisabled();
    await user.click(screen.getByText('Compare services side by side'));
    expect(play).toBeEnabled();

    await user.click(screen.getByRole('button', { name: /File type/ }));
    await user.click(screen.getByRole('option', { name: 'MP3' }));
    expect(play).toBeDisabled();
  });
});

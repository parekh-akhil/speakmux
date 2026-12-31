import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeAudioContext } from '../../test/audio';
import { gateway, resetAdmin } from '../../test/gateway';
import { FakeSocket } from '../../test/live';
import { renderAt } from '../../test/render';

/** The microphone of the tests: what it gives the page, and whether it is open. */
const microphone = vi.hoisted(() => ({
  hears: null as ((samples: Float32Array) => void) | null,
  problem: null as string | null,
}));
vi.mock('../../audio/microphone', () => ({
  canRecord: () => true,
  openMicrophone: (hears: (samples: Float32Array) => void) => {
    if (microphone.problem !== null) return Promise.reject(new Error(microphone.problem));
    microphone.hears = hears;
    return Promise.resolve({
      rate: 16_000,
      close: () => {
        microphone.hears = null;
        return Promise.resolve();
      },
    });
  },
}));

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
beforeEach(() => {
  FakeSocket.made = [];
  FakeAudioContext.made = [];
  microphone.problem = null;
  vi.stubGlobal('WebSocket', FakeSocket);
  vi.stubGlobal('AudioContext', FakeAudioContext);
});
afterEach(() => {
  vi.unstubAllGlobals();
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

const HEARD = 'conversation.item.input_audio_transcription.';
const SAID = 'response.output_audio_transcript.';

/** The gateway has the agent `helper` beside its models. */
function withAgent() {
  const data = [
    { id: 'everyday-voice', owned_by: 'speakmux', speakmux: { kinds: ['tts'] } },
    { id: 'helper', owned_by: 'speakmux', speakmux: { kinds: ['agent'] } },
  ];
  gateway.use(
    http.get('*/admin/api/playground/models', () => HttpResponse.json({ object: 'list', data })),
  );
}

/** A conversation that has begun. */
async function talking() {
  withAgent();
  const user = userEvent.setup();
  renderAt('/talk');
  await user.click(
    await screen.findByRole('button', { name: 'Start talking' }, { timeout: 5_000 }),
  );
  await screen.findByRole('button', { name: 'End the conversation' });
  const socket = FakeSocket.made[0]!;
  act(() => socket.open());
  act(() => socket.says({ type: 'session.updated' }));
  return { user, socket, audio: FakeAudioContext.made[0]! };
}

/** You say `text`, which becomes the item `id`. */
const youSay = (socket: FakeSocket, id: string, text: string) =>
  act(() => {
    socket.says({ type: 'input_audio_buffer.speech_started', item_id: id });
    socket.says({ type: 'input_audio_buffer.committed', item_id: id });
    socket.says({ type: `${HEARD}completed`, item_id: id, transcript: text });
  });

/** The agent says `text` with a second of sound, as the item `id`. */
const agentSays = (socket: FakeSocket, id: string, text: string) =>
  act(() => {
    socket.says({ type: 'response.created' });
    socket.says({ type: `${SAID}delta`, item_id: id, delta: text });
    const delta = btoa('\0'.repeat(48_000));
    socket.says({ type: 'response.output_audio.delta', item_id: id, delta });
  });

const done = (socket: FakeSocket, id: string, text: string) =>
  act(() => {
    socket.says({ type: `${SAID}done`, item_id: id, transcript: text });
    socket.says({
      type: 'response.done',
      response: { status: 'completed', speakmux: { first_audio_ms: 640 } },
    });
  });

describe('Talk', () => {
  it('holds a conversation and shows both sides of it', async () => {
    const { user, socket, audio } = await talking();
    expect(String(socket.url)).toMatch(/^ws:.*\/playground\/realtime\?model=helper$/);
    expect(socket.sent[0]?.session).toEqual({
      type: 'realtime',
      audio: { input: { format: { type: 'audio/pcm', rate: 16_000 } } },
    });
    expect(screen.getByText('Your turn: say something')).toBeVisible();

    act(() => microphone.hears?.(new Float32Array(1_600)));
    expect(socket.sent.at(-1)?.type).toBe('input_audio_buffer.append');
    youSay(socket, 'u1', 'Hello there');
    expect(screen.getByText('It is thinking')).toBeVisible();
    agentSays(socket, 'a1', 'Good morning.');
    expect(screen.getByText(/It is speaking/)).toBeVisible();
    done(socket, 'a1', 'Good morning.');
    expect(screen.getByText(/It is speaking/)).toBeVisible();
    act(() => audio.sources[0]?.onended?.());
    expect(screen.getByText('Your turn: say something')).toBeVisible();

    const said = within(screen.getByRole('list', { name: 'What was said' }));
    expect(said.getAllByRole('listitem').map((item) => item.textContent)).toEqual([
      'YouHello there',
      'AgentGood morning.',
    ]);
    expect(screen.getByText('The last answer began after 640 milliseconds.')).toBeVisible();

    await user.click(screen.getByRole('button', { name: 'End the conversation' }));
    expect(microphone.hears).toBeNull();
    expect(socket.readyState).toBe(FakeSocket.CLOSED);
    expect(audio.state).toBe('closed');
    expect(screen.getByText('Good morning.')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Start talking' })).toBeEnabled();
  });

  it('stops the agent when you speak over it, and tells the gateway what you heard', async () => {
    const { socket, audio } = await talking();
    youSay(socket, 'u1', 'Tell me a story');
    agentSays(socket, 'a1', 'Once upon a time');
    audio.currentTime = 0.6;

    act(() => socket.says({ type: 'input_audio_buffer.speech_started', item_id: 'u2' }));

    expect(audio.sources[0]?.isStopped).toBe(true);
    expect(socket.sent.at(-1)).toMatchObject({
      type: 'conversation.item.truncate',
      item_id: 'a1',
      audio_end_ms: 500,
    });
    expect(screen.getByText('It hears you')).toBeVisible();
    expect(screen.getByText('You spoke before it was done.')).toBeVisible();
  });

  it('goes on after an answer or a phrase that failed', async () => {
    const { socket } = await talking();
    const error = { code: 'provider_timeout', message: 'zq' };
    youSay(socket, 'u1', 'Hello');
    act(() => {
      socket.says({ type: 'response.created' });
      socket.says({
        type: 'response.done',
        response: { status: 'failed', status_details: { error } },
      });
    });
    expect(screen.getByText('The agent could not answer that')).toBeVisible();
    expect(screen.getByText(/it took too long to answer/)).toBeVisible();

    youSay(socket, 'u2', 'Again');
    expect(screen.queryByText('The agent could not answer that')).toBeNull();
    act(() => {
      socket.says({ type: 'input_audio_buffer.committed', item_id: 'u3' });
      socket.says({ type: `${HEARD}failed`, item_id: 'u3', error });
    });
    expect(screen.getByText('The agent could not answer that')).toBeVisible();
    act(() => {
      socket.says({ type: 'input_audio_buffer.committed', item_id: 'u4' });
      socket.says({ type: `${HEARD}completed`, item_id: 'u4', transcript: '' });
    });
    expect(
      screen.getAllByRole('listitem').filter((item) => /^You/.test(item.textContent)),
    ).toHaveLength(2);
  });

  it('says why a conversation ended by itself', async () => {
    const { user, socket } = await talking();
    act(() => {
      const error = { code: 'chain_exhausted', message: 'none could' };
      socket.says({ type: 'error', error });
      socket.lose();
    });
    expect(screen.getByRole('alert')).toHaveTextContent('no service of the route could answer');
    expect(microphone.hears).toBeNull();

    await user.click(screen.getByRole('button', { name: 'Start talking' }));
    await waitFor(() => expect(FakeSocket.made).toHaveLength(2));
    const second = FakeSocket.made[1]!;
    act(() => second.open());
    act(() => second.says({ type: 'error', error: { code: 'session_expired', message: '' } }));
    expect(screen.getByText('The conversation reached its time limit')).toBeVisible();
  });

  it('says why a conversation was refused', async () => {
    withAgent();
    gateway.use(
      http.get('*/admin/api/playground/realtime', () =>
        HttpResponse.json(
          { error: { code: 'too_many_sessions', message: 'zq', type: 'rate_limit_error' } },
          { status: 429 },
        ),
      ),
    );
    const user = userEvent.setup();
    renderAt('/talk');
    await user.click(await screen.findByRole('button', { name: 'Start talking' }));
    await waitFor(() => expect(FakeSocket.made).toHaveLength(1));
    act(() => FakeSocket.made[0]?.lose());
    expect(await screen.findByRole('alert')).toHaveTextContent('too many live sessions are open');
  });

  it('says what to do about the microphone', async () => {
    withAgent();
    microphone.problem = 'refused';
    const user = userEvent.setup();
    renderAt('/talk');
    await user.click(await screen.findByRole('button', { name: 'Start talking' }));
    expect(await screen.findByText('The browser did not allow the microphone')).toBeVisible();
    expect(FakeAudioContext.made[0]?.state).toBe('closed');
  });

  it('shows how to set up an agent when there is none', async () => {
    renderAt('/talk');
    expect(await screen.findByText('No voice agent is set up yet')).toBeVisible();
    expect(screen.getByText(/\[agents\.assistant\]/)).toBeVisible();
  });
});

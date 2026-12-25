import { http, HttpResponse } from 'msw';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeSocket } from '../test/live';
import { gateway } from '../test/gateway';
import { GatewayError } from './gateway';
import { openLive, settledText, type LiveWords } from './live';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
beforeEach(() => {
  FakeSocket.made = [];
  vi.stubGlobal('WebSocket', FakeSocket);
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  gateway.resetHandlers();
});
afterAll(() => gateway.close());

/** A line and what the page was last told of it. */
function open(request = { model: 'listen' }) {
  const told: LiveWords[] = [];
  const line = openLive(request, (words) => told.push(words));
  const socket = FakeSocket.made[0]!;
  return { line, socket, last: () => told[told.length - 1]! };
}

const PIECE = new Int16Array(1_600);

describe('a live transcription', () => {
  it('sends its settings first, then the audio, also what came before it was open', () => {
    const request = { model: 'groq/live-1', language: 'hi', prompt: 'Ahmedabad' };
    const { line, socket, last } = open(request);
    expect(String(socket.url)).toMatch(/^ws:.*\/playground\/realtime\?intent=transcription$/);

    line.send(new Int16Array([1, -2]));
    expect(socket.sent).toEqual([]);
    socket.open();
    line.send(PIECE);

    expect(socket.sent[0]?.session?.audio.input).toEqual({
      format: { type: 'audio/pcm', rate: 16_000 },
      transcription: { model: 'groq/live-1', language: 'hi', prompt: 'Ahmedabad' },
    });
    expect(atob(socket.sent[1]?.audio ?? '')).toBe('\x01\x00\xfe\xff');
    expect(socket.sent).toHaveLength(3);
    expect(last().seconds).toBeCloseTo(0.1, 3);
  });

  it('keeps settled words apart from those that may change', () => {
    const { line, socket, last } = open();
    socket.open();
    socket.updated();
    expect(last().status).toBe('listening');
    expect(last().rate).toEqual({ usdPerHour: 36, asOf: '2026-12-24' });
    expect(last().routing?.attempts.map((attempt) => attempt.outcome)).toEqual([
      'provider_quota',
      'ok',
    ]);
    line.send(PIECE);
    expect(last().firstMs).toBeNull();

    socket.partial('what is');
    expect(last().partial).toBe('what is');
    expect(last().firstMs).not.toBeNull();
    socket.delta('a', 'What is');
    socket.partial('the wea');
    socket.delta('a', ' the weather?');
    socket.completed('a', 'What is the weather?');
    socket.partial('and to');

    expect(settledText(last())).toBe('What is the weather?');
    expect(last().partial).toBe('and to');
    expect(last().language).toBe('en');
    socket.completed('b', 'And tomorrow?');
    expect(settledText(last())).toBe('What is the weather? And tomorrow?');
  });

  it('waits for the last words when the speaker is done, then closes', () => {
    vi.useFakeTimers();
    const { line, socket, last } = open();
    socket.open();
    socket.updated();
    line.send(PIECE);
    socket.committed('a');

    line.finish();
    line.send(PIECE);
    expect(socket.sent.map((message) => message.type)).toEqual([
      'session.update',
      'input_audio_buffer.append',
      'input_audio_buffer.commit',
    ]);
    expect(last().status).toBe('finishing');
    // The pause ended a phrase before the gateway had heard of the end.
    socket.completed('a', 'One.');
    vi.advanceTimersByTime(1_000);
    expect(last().status).toBe('finishing');
    socket.committed('b');
    socket.completed('b', '');
    vi.advanceTimersByTime(1_000);

    expect(last().status).toBe('over');
    expect(settledText(last())).toBe('One.');
    expect(socket.readyState).toBe(FakeSocket.CLOSED);
  });

  it('shows the words of a phrase once, settled or not', () => {
    const { socket, last } = open();
    socket.open();
    socket.updated();
    socket.delta('a', 'What is');
    socket.partial('What is the weather', 'a');
    expect(settledText(last())).toBe('What is');
    expect(last().partial).toBe(' the weather');

    // Another service heard the phrase again, and heard it differently.
    socket.partial('Water is the weather', 'a');
    expect(settledText(last())).toBe('');
    expect(last().partial).toBe('Water is the weather');
    socket.completed('a', 'What is the weather?');
    expect(settledText(last())).toBe('What is the weather?');
    expect(last().partial).toBe('');
  });

  it('does not wait for ever for them', () => {
    vi.useFakeTimers();
    const { line, socket, last } = open();
    socket.open();
    socket.updated();
    line.send(PIECE);
    line.finish();
    vi.advanceTimersByTime(10_000);
    expect(last().status).toBe('over');
  });

  it('is over, not failed, at a limit of time', () => {
    const { socket, last } = open();
    socket.open();
    socket.updated();
    socket.delta('a', 'One.');
    socket.says({ type: 'error', error: { code: 'session_expired', message: 'too long' } });
    expect(last()).toMatchObject({ status: 'over', expired: true, error: null });
    expect(settledText(last())).toBe('One.');
  });

  it('keeps its words when it breaks off, and says why', () => {
    const { socket, last } = open();
    socket.open();
    socket.updated();
    socket.delta('a', 'One.');
    socket.says({ type: 'error', error: { code: 'provider_error', message: 'broke off' } });
    socket.lose();
    expect(last().status).toBe('failed');
    expect(last().error).toMatchObject({ code: 'provider_error', message: 'broke off' });
    expect(settledText(last())).toBe('One.');
  });

  it('asks the gateway why, when the browser only says that it was refused', async () => {
    gateway.use(
      http.get('*/admin/api/playground/realtime', () =>
        HttpResponse.json(
          { error: { code: 'too_many_sessions', message: 'enough', param: null } },
          { status: 429 },
        ),
      ),
    );
    const { socket, last } = open();
    socket.lose();
    await vi.waitFor(() => expect(last().status).toBe('failed'));
    expect((last().error as GatewayError).code).toBe('too_many_sessions');
  });
});

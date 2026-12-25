/**
 * Speech as it arrives: the playground's speech endpoint with
 * `stream_format: "sse"`, whose answer is events with parts of the audio in
 * base64 (docs/api.md, "Streamed speech").
 */
import { GatewayError, send, SPEECH, speechBody, type SpeechRequest } from './gateway';
import { parseRouting, type Routing } from './routing';

/** What a listener hears of a streamed answer while it arrives. */
export interface Arrival {
  /** The first sound is here, from the service `routing` names. */
  onStart: (routing: Routing) => void;
  /** The next part of the file, the first of them with its header. */
  onAudio: (part: Uint8Array) => void;
}

/** A streamed answer once all of it has arrived. */
export interface StreamedSpeech {
  /** The parts of the file, in order. */
  parts: Uint8Array[];
  routing: Routing;
  /** The milliseconds from asking until the first sound. */
  firstMs: number;
  /** The milliseconds from asking until all of it was here. */
  totalMs: number;
}

/** The code of an answer that broke off, the one Activity gives it too. */
const BROKEN = 'stream_broken';

/** Whether `error` says that this gateway streams nothing: `[streaming]` is off. */
export function isStreamingOff(error: unknown): boolean {
  return error instanceof GatewayError && error.status === 400 && error.param === 'stream_format';
}

/** Speaks `request` as WAV and gives the audio as it arrives. */
export async function speakAsItArrives(
  request: SpeechRequest,
  arrival: Arrival,
  signal?: AbortSignal,
): Promise<StreamedSpeech> {
  const asked = performance.now();
  const response = await send(SPEECH, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ...speechBody(request), stream_format: 'sse' }),
    signal,
  });
  const routing = parseRouting(response.headers);
  const parts: Uint8Array[] = [];
  let firstMs = 0;
  for await (const event of eventsOf(response, routing)) {
    if (event.type === 'speech.audio.delta' && typeof event.audio === 'string') {
      const part = Uint8Array.from(atob(event.audio), (letter) => letter.charCodeAt(0));
      if (parts.length === 0) {
        firstMs = performance.now() - asked;
        arrival.onStart(routing);
      }
      parts.push(part);
      arrival.onAudio(part);
    } else if (event.type === 'speech.audio.done') {
      return { parts, routing, firstMs, totalMs: performance.now() - asked };
    } else if (event.type === 'error') {
      throw broken(routing, event.error);
    }
  }
  throw broken(routing);
}

interface SpeechEvent {
  type?: string;
  audio?: unknown;
  error?: { code?: unknown; message?: unknown };
}

/** The error of an answer that broke off, with what the gateway said of it. */
function broken(routing: Routing, said?: SpeechEvent['error']): GatewayError {
  const text = (value: unknown) => (typeof value === 'string' ? value : 'unknown');
  const message = said
    ? `${text(said.code)}: ${text(said.message)}`
    : 'The answer ended before the speech did.';
  return new GatewayError(200, BROKEN, message, null, routing);
}

/** The events of `response`, each once all of it has arrived. */
async function* eventsOf(response: Response, routing: Routing): AsyncGenerator<SpeechEvent> {
  if (response.body === null) return;
  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let held = '';
  try {
    for (;;) {
      let read: ReadableStreamReadResult<Uint8Array>;
      try {
        read = await reader.read();
      } catch (cause) {
        if (cause instanceof DOMException && cause.name === 'AbortError') throw cause;
        throw broken(routing);
      }
      if (read.done) return;
      held += decoder.decode(read.value, { stream: true });
      const events = held.split('\n\n');
      held = events.pop() ?? '';
      for (const event of events) {
        const data = event.startsWith('data: ') ? event.slice('data: '.length) : null;
        if (data !== null) yield JSON.parse(data) as SpeechEvent;
      }
    }
  } finally {
    // Ends the request when the reader of the events left before its end.
    void reader.cancel().catch(() => undefined);
  }
}

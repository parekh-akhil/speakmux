/**
 * A live transcription: the playground's WebSocket, which has the messages
 * of `GET /v1/realtime` (docs/api.md). Audio goes in while someone speaks,
 * and the words come back.
 */
import { GatewayError, send } from './gateway';
import { parseAttempts, type Routing } from './routing';
import { PIECE_RATE } from '../audio/pieces';

const PATH = '/admin/api/playground/realtime?intent=transcription';
const TRANSCRIPTION = 'conversation.item.input_audio_transcription.';

/** How long the last words may take once the speaker is done, in milliseconds. */
const LAST_WORDS_MS = 8_000;

/** How long after the last phrase another one may still be ended by a pause. */
const SETTLED_MS = 300;

/** What a live transcription is asked for. */
export interface LiveRequest {
  model: string;
  language?: string;
  prompt?: string;
}

/** A phrase: what is said between two pauses. */
export interface Phrase {
  id: string;
  /** The words that will not change. */
  text: string;
}

/** What is known of a live transcription so far. */
export interface LiveWords {
  /** `finishing` once the speaker is done, until the last words are here. */
  status: 'opening' | 'listening' | 'finishing' | 'over' | 'failed';
  phrases: Phrase[];
  /** The words after them that may still change. */
  partial: string;
  /** The language the service heard, when it says. */
  language: string | null;
  routing: Routing | null;
  /** The price of an hour, when it is known, and the date it was read. */
  rate: { usdPerHour: number; asOf: string } | null;
  /** The milliseconds from the first audio to the first words. */
  firstMs: number | null;
  /** The seconds of audio sent. */
  seconds: number;
  /** Whether the gateway ended it at a limit of time. */
  expired: boolean;
  error: unknown;
}

/** An open live transcription. */
export interface LiveLine {
  /** Sends the next piece of audio, 16-bit at PIECE_RATE. */
  send: (piece: Int16Array) => void;
  /** Says that the speaker is done; the last words still come. */
  finish: () => void;
  /** Ends it at once. */
  stop: () => void;
}

const NOTHING: LiveWords = {
  status: 'opening',
  phrases: [],
  partial: '',
  language: null,
  routing: null,
  rate: null,
  firstMs: null,
  seconds: 0,
  expired: false,
  error: null,
};

/** The words of `words` that will not change. */
export function settledText(words: LiveWords): string {
  return words.phrases
    .map((phrase) => phrase.text.trim())
    .filter(Boolean)
    .join(' ');
}

/** Whether `words` will not change any more. */
export function isOver(words: LiveWords): boolean {
  return words.status === 'over' || words.status === 'failed';
}

/** Opens a live transcription; `onChange` hears of it whenever more is known. */
export function openLive(request: LiveRequest, onChange: (words: LiveWords) => void): LiveLine {
  const address = new URL(PATH, window.location.href);
  address.protocol = address.protocol === 'https:' ? 'wss:' : 'ws:';
  const socket = new WebSocket(address);
  let words = NOTHING;
  /** Pieces that came before the socket was open. */
  const waiting: string[] = [];
  let firstSent: number | null = null;
  /** The phrases that were ended and whose words are not all here. */
  const ended = new Set<string>();
  let committed = false;
  let answered = false;
  let timer: number | undefined;

  const change = (changes: Partial<LiveWords>) => {
    if (isOver(words)) return;
    words = { ...words, ...changes };
    onChange(words);
  };
  const say = (message: object) => {
    const text = JSON.stringify(message);
    if (socket.readyState === WebSocket.OPEN) socket.send(text);
    else if (socket.readyState === WebSocket.CONNECTING) waiting.push(text);
  };
  const over = (changes: Partial<LiveWords>) => {
    window.clearTimeout(timer);
    change({ partial: '', ...changes });
    socket.close(1000);
  };
  const fail = (code: string, message: string, param: string | null = null, status = 101) =>
    over({
      status: 'failed',
      error: new GatewayError(status, code, message, param, words.routing),
    });

  /** Gives the last words their time from now on. */
  const hurry = () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => over({ status: 'over' }), LAST_WORDS_MS);
  };

  /** Ends the line once every phrase that was ended has its words. */
  const settle = () => {
    if (!answered || ended.size > 0) return;
    window.clearTimeout(timer);
    timer = window.setTimeout(() => over({ status: 'over' }), SETTLED_MS);
  };

  socket.onopen = () => {
    for (const text of [JSON.stringify(settings(request)), ...waiting]) socket.send(text);
    waiting.length = 0;
  };
  socket.onmessage = (message: MessageEvent<string>) => {
    const event = JSON.parse(message.data) as LiveEvent;
    const said = event.delta ?? event.transcript ?? '';
    if (said && words.firstMs === null && firstSent !== null) {
      change({ firstMs: performance.now() - firstSent });
    }
    switch (event.type) {
      case 'session.updated':
        change({ ...opened(event.speakmux), status: committed ? 'finishing' : 'listening' });
        if (committed) hurry();
        break;
      case 'speakmux.transcript.partial':
        change(early(words.phrases, event.item_id ?? '', said));
        break;
      case `${TRANSCRIPTION}delta`:
        change({ partial: '', phrases: added(words.phrases, event.item_id ?? '', said) });
        break;
      case 'input_audio_buffer.committed':
        ended.add(event.item_id ?? '');
        if (committed) answered = true;
        break;
      case `${TRANSCRIPTION}completed`: {
        const id = event.item_id ?? '';
        const others = words.phrases.filter((phrase) => phrase.id !== id);
        change({
          partial: '',
          phrases: said ? [...others, { id, text: said }] : others,
          language: event.speakmux?.language ?? words.language,
        });
        ended.delete(id);
        settle();
        break;
      }
      case 'error': {
        const { code = 'unknown', message: why = '', param = null } = event.error ?? {};
        if (code === 'session_expired') over({ status: 'over', expired: true });
        else fail(code, why, param);
        break;
      }
      default:
    }
  };
  socket.onclose = () => {
    if (isOver(words)) return;
    if (words.status !== 'opening') {
      fail('stream_broken', 'The connection ended before the transcription did.');
      return;
    }
    // A browser does not say why a WebSocket was refused; the same request
    // without one does.
    void send(PATH, {}).catch((error: unknown) => {
      const known = error instanceof GatewayError && error.code !== 'invalid_request';
      if (known) over({ status: 'failed', error });
      else fail('network', 'The live transcription could not be opened.');
    });
  };

  return {
    send: (piece) => {
      if (committed || isOver(words)) return;
      firstSent ??= performance.now();
      say({ type: 'input_audio_buffer.append', audio: base64(piece) });
      change({ seconds: words.seconds + piece.length / PIECE_RATE });
    },
    finish: () => {
      if (committed || isOver(words)) return;
      committed = true;
      if (firstSent === null) {
        over({ status: 'over' });
        return;
      }
      say({ type: 'input_audio_buffer.commit' });
      // One that is still opening has its own limits, those of the gateway.
      if (words.status !== 'listening') return;
      change({ status: 'finishing' });
      hurry();
    },
    stop: () => over({ status: 'over' }),
  };
}

/** An event of the gateway, with the fields this page reads. */
interface LiveEvent {
  type: string;
  item_id?: string;
  delta?: string;
  transcript?: string;
  error?: { code?: string; message?: string; param?: string | null };
  speakmux?: {
    provider?: string;
    model?: string;
    attempts?: string;
    language?: string | null;
    cost?: { usd_per_hour: number; price_as_of: string };
  };
}

function settings(request: LiveRequest): object {
  const transcription: Record<string, string> = { model: request.model };
  if (request.language) transcription.language = request.language;
  if (request.prompt) transcription.prompt = request.prompt;
  const input = { format: { type: 'audio/pcm', rate: PIECE_RATE }, transcription };
  return { type: 'session.update', session: { type: 'transcription', audio: { input } } };
}

/** What `session.updated` says of who listens and what that costs. */
function opened(said: LiveEvent['speakmux']): Pick<LiveWords, 'routing' | 'rate'> {
  const cost = said?.cost;
  return {
    routing: {
      provider: said?.provider ?? null,
      model: said?.model ?? null,
      latencyMs: null,
      ...parseAttempts(said?.attempts ?? null),
      ignored: [],
      cost: null,
      language: said?.language ?? null,
    },
    rate: cost ? { usdPerHour: cost.usd_per_hour, asOf: cost.price_as_of } : null,
  };
}

/** `phrases` with `text` added to the end of the phrase `id`. */
function added(phrases: Phrase[], id: string, text: string): Phrase[] {
  return phrases.some((phrase) => phrase.id === id)
    ? phrases.map((phrase) => (phrase.id === id ? { id, text: phrase.text + text } : phrase))
    : [...phrases, { id, text }];
}

/**
 * The words of the phrase `id` that may still change. The gateway repeats
 * the settled ones before them. When they differ from those, another service
 * went on with the phrase and all of it may change.
 */
function early(
  phrases: Phrase[],
  id: string,
  text: string,
): Pick<LiveWords, 'phrases' | 'partial'> {
  const settled = phrases.find((phrase) => phrase.id === id)?.text ?? '';
  return text.startsWith(settled)
    ? { phrases, partial: text.slice(settled.length) }
    : { phrases: phrases.filter((phrase) => phrase.id !== id), partial: text };
}

/** The bytes of `piece`, little-endian, in base64. */
function base64(piece: Int16Array): string {
  const bytes = new Uint8Array(piece.length * 2);
  const view = new DataView(bytes.buffer);
  piece.forEach((sample, index) => view.setInt16(index * 2, sample, true));
  return btoa(String.fromCharCode(...bytes));
}

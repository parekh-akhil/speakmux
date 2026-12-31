/**
 * A conversation with a voice agent: the playground's WebSocket, which has
 * the messages of `GET /v1/realtime?model=` (docs/api.md). What the
 * microphone hears goes in, and the agent's voice and both sides' words come
 * back.
 */
import { GatewayError, send } from './gateway';
import { fromBase64, socketAddress, toBase64 } from './bytes';
import { PIECE_RATE } from '../audio/pieces';
import type { AgentVoice } from '../audio/voice';

const PATH = '/admin/api/playground/realtime';
const HEARD = 'conversation.item.input_audio_transcription.';
const SAID = 'response.output_audio_transcript.';

/** What one side said at a time. */
export interface Turn {
  id: string;
  who: 'you' | 'agent';
  text: string;
  /** Whether the text will not change any more. */
  isWhole: boolean;
  /** Whether someone spoke over it. */
  isCut: boolean;
}

/** What is known of a conversation so far. */
export interface Conversation {
  status: 'opening' | 'open' | 'over' | 'failed';
  turns: Turn[];
  /** What happens now: the agent waits, hears you, makes an answer, or speaks. */
  now: 'waiting' | 'hearing' | 'thinking' | 'speaking';
  /** The milliseconds from the start of the last answer to its first sound. */
  firstMs: number | null;
  /** Why the last answer or phrase failed; the conversation goes on. */
  missed: GatewayError | null;
  /** Whether the gateway ended it at a limit of time. */
  expired: boolean;
  /** Why the conversation failed. */
  error: unknown;
}

/** An open conversation. */
export interface TalkLine {
  /** Sends the next piece of audio, 16-bit at PIECE_RATE. */
  send: (piece: Int16Array) => void;
  /** Says that everything the agent said so far has been heard. */
  quiet: () => void;
  /** Ends it. */
  stop: () => void;
}

const NOTHING: Conversation = {
  status: 'opening',
  turns: [],
  now: 'waiting',
  firstMs: null,
  missed: null,
  expired: false,
  error: null,
};

/** Whether `talk` will not change any more. */
export function isDone(talk: Conversation): boolean {
  return talk.status === 'over' || talk.status === 'failed';
}

/** An event of the gateway, with the fields this page reads. */
interface TalkEvent {
  type: string;
  item_id?: string;
  delta?: string;
  transcript?: string;
  error?: Failure;
  response?: {
    status?: string;
    status_details?: { error?: Failure } | null;
    speakmux?: { first_audio_ms?: number | null };
  };
}

interface Failure {
  code?: string;
  message?: string;
  param?: string | null;
}

/**
 * Opens a conversation with `agent`, which speaks with `voice`; `onChange`
 * hears of it whenever more is known.
 */
export function openTalk(
  agent: string,
  voice: AgentVoice,
  onChange: (talk: Conversation) => void,
): TalkLine {
  const path = `${PATH}?${new URLSearchParams({ model: agent }).toString()}`;
  const socket = new WebSocket(socketAddress(path));
  let talk = NOTHING;
  /** What was said before the settings were taken. */
  const waiting: string[] = [];
  /** The error said last, when nothing came after it: why the gateway then closes. */
  let last: GatewayError | null = null;
  /** Whether the agent has more of its answer to send. */
  let answering = false;

  const change = (changes: Partial<Conversation>) => {
    if (isDone(talk)) return;
    talk = { ...talk, ...changes };
    onChange(talk);
  };
  const say = (message: object) => {
    const text = JSON.stringify(message);
    if (socket.readyState === WebSocket.OPEN) socket.send(text);
    else if (socket.readyState === WebSocket.CONNECTING) waiting.push(text);
  };
  const over = (changes: Partial<Conversation>) => {
    voice.stop();
    change({ now: 'waiting', ...changes });
    socket.close(1000);
  };
  const turn = (id: string, who: Turn['who'], edit: (turn: Turn) => Partial<Turn>) => {
    const found = talk.turns.find((other) => other.id === id);
    const old = found ?? { id, who, text: '', isWhole: false, isCut: false };
    const made = { ...old, ...edit(old) };
    return found
      ? talk.turns.map((other) => (other.id === id ? made : other))
      : [...talk.turns, made];
  };

  /** Someone speaks: the agent falls silent, and forgets what was not heard. */
  const interrupted = () => {
    const cut = voice.hush();
    if (cut === null) return;
    say({
      type: 'conversation.item.truncate',
      item_id: cut.item,
      content_index: 0,
      audio_end_ms: cut.ms,
    });
    change({ turns: turn(cut.item, 'agent', () => ({ isCut: true, isWhole: true })) });
  };

  socket.onopen = () => {
    const input = { format: { type: 'audio/pcm', rate: PIECE_RATE } };
    const settings = { type: 'session.update', session: { type: 'realtime', audio: { input } } };
    for (const text of [JSON.stringify(settings), ...waiting]) socket.send(text);
    waiting.length = 0;
  };
  socket.onmessage = (message: MessageEvent<string>) => {
    const event = JSON.parse(message.data) as TalkEvent;
    const id = event.item_id ?? '';
    const text = event.delta ?? event.transcript ?? '';
    if (event.type !== 'error') last = null;
    switch (event.type) {
      case 'session.updated':
        change({ status: 'open' });
        break;
      case 'input_audio_buffer.speech_started':
        interrupted();
        change({ now: 'hearing' });
        break;
      case 'input_audio_buffer.committed':
        change({ now: 'thinking', missed: null, turns: turn(id, 'you', () => ({})) });
        break;
      case `${HEARD}delta`:
        change({ turns: turn(id, 'you', (old) => ({ text: old.text + text })) });
        break;
      case `${HEARD}completed`:
        // A noise with no words in it is no turn.
        if (text.trim() === '') {
          change({ now: 'waiting', turns: talk.turns.filter((other) => other.id !== id) });
        } else change({ turns: turn(id, 'you', () => ({ text, isWhole: true })) });
        break;
      case `${HEARD}failed`:
        change({
          now: 'waiting',
          missed: problem(event.error),
          turns: talk.turns.filter((other) => other.id !== id),
        });
        break;
      case 'response.created':
        answering = true;
        change({ now: 'thinking', missed: null });
        break;
      case `${SAID}delta`:
        change({ turns: turn(id, 'agent', (old) => ({ text: old.text + text })) });
        break;
      case `${SAID}done`:
        change({ turns: turn(id, 'agent', () => ({ isWhole: true })) });
        break;
      case 'response.output_audio.delta':
        voice.push(id, fromBase64(text));
        if (talk.now === 'thinking') change({ now: 'speaking' });
        break;
      case 'response.done': {
        answering = false;
        const { status, status_details: details, speakmux } = event.response ?? {};
        change({
          firstMs: speakmux?.first_audio_ms ?? talk.firstMs,
          ...(status === 'failed' ? { missed: problem(details?.error) } : {}),
          // An answer without a sound has none to wait for.
          ...(talk.now === 'thinking' ? { now: 'waiting' as const } : {}),
        });
        break;
      }
      case 'error': {
        const error = problem(event.error);
        if (error.code === 'session_expired') over({ status: 'over', expired: true });
        else {
          // Most end nothing: an answer or a phrase that did not work.
          last = error;
          change({ missed: error });
        }
        break;
      }
      default:
    }
  };
  socket.onclose = () => {
    if (isDone(talk)) return;
    if (talk.status !== 'opening' || last !== null) {
      const why = 'The connection ended before the conversation did.';
      const error = last ?? problem({ code: 'stream_broken', message: why });
      over({ status: 'failed', error, missed: null });
      return;
    }
    // A browser does not say why a WebSocket was refused; the same request
    // without one does.
    void send(path, {}).catch((error: unknown) => {
      const known = error instanceof GatewayError && error.code !== 'invalid_request';
      const why = 'The conversation could not be opened.';
      over({
        status: 'failed',
        error: known ? error : problem({ code: 'network', message: why }),
      });
    });
  };

  return {
    send: (piece) => {
      if (!isDone(talk)) say({ type: 'input_audio_buffer.append', audio: toBase64(piece) });
    },
    quiet: () => {
      if (talk.now === 'speaking') change({ now: answering ? 'thinking' : 'waiting' });
    },
    stop: () => over({ status: 'over' }),
  };
}

function problem(failure: Failure | undefined): GatewayError {
  const { code = 'unknown', message = '', param = null } = failure ?? {};
  return new GatewayError(101, code, message, param, null);
}

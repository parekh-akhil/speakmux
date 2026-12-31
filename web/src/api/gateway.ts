/**
 * The playground's client: models, voices, speech and transcription, through
 * the admin API's playground (`/admin/api/playground/`), which runs the same
 * handlers as the public API apps call. The page is served by the gateway,
 * so every request goes to its own origin, with the admin's session cookie;
 * the browser never holds a gateway key.
 */
import { parseRouting, type Routing } from './routing';

/** What a model does; an agent holds a conversation. */
export type ModelKind = 'stt' | 'tts' | 'agent';

/** A model a request may name: a route (chain), a voice agent or a `provider/model`. */
export interface Model {
  /** What a request sends as `model`. */
  id: string;
  /** `speakmux` for a route, otherwise the provider entry. */
  ownedBy: string;
  /** Whether it is a route or an agent of the configuration. */
  isRoute: boolean;
  /** Whether it turns speech into text, text into speech, or both, or is a voice agent. */
  kinds: ModelKind[];
}

/** A voice of a text-to-speech model. */
export interface Voice {
  id: string;
  name: string;
  languages: string[];
}

/** The voices of one target: the model itself, or one target of a route. */
export interface VoiceGroup {
  target: string;
  voices: Voice[];
}

/** An error answer of the gateway, in the OpenAI shape, or a network failure. */
export class GatewayError extends Error {
  /** The HTTP status, or 0 when the gateway did not answer. */
  readonly status: number;
  /** The gateway's code, such as `invalid_api_key`, or `network` without an answer. */
  readonly code: string;
  /** The field the error is about, when the gateway names one. */
  readonly param: string | null;
  /** How the request was routed, when the answer says. */
  readonly routing: Routing | null;
  /** The seconds to wait before trying again, when the answer says. */
  retryAfter: number | null = null;
  /** The problems of a configuration the gateway would not apply. */
  problems: string[] = [];
  /** The version of the settings file now, when it changed since it was read. */
  version: string | null = null;

  constructor(
    status: number,
    code: string,
    message: string,
    param: string | null = null,
    routing: Routing | null = null,
  ) {
    super(message);
    this.name = 'GatewayError';
    this.status = status;
    this.code = code;
    this.param = param;
    this.routing = routing;
  }
}

/** Where the playground is. */
const PLAYGROUND = '/admin/api/playground';

/** The playground's speech endpoint. */
export const SPEECH = `${PLAYGROUND}/speech`;

/** Whether `error` says that the session has ended and the admin must sign in. */
export function isSignedOut(error: unknown): boolean {
  return error instanceof GatewayError && error.code === 'not_signed_in';
}

/** Sends one request to the gateway; an error answer is thrown as a `GatewayError`. */
export async function send(path: string, init: RequestInit): Promise<Response> {
  const headers = new Headers(init.headers);
  // Every change to the admin API carries this header, which a page of
  // another site cannot add.
  headers.set('X-Speakmux-Request', '1');
  let response: Response;
  try {
    response = await fetch(path, {
      ...init,
      headers,
      credentials: 'same-origin',
      cache: 'no-store',
    });
  } catch (cause) {
    if (cause instanceof DOMException && cause.name === 'AbortError') {
      throw cause;
    }
    throw new GatewayError(0, 'network', 'The gateway did not answer.');
  }
  if (!response.ok) {
    throw await toError(response);
  }
  return response;
}

async function toError(response: Response): Promise<GatewayError> {
  const routing = parseRouting(response.headers);
  try {
    const body = (await response.json()) as {
      error?: { code?: unknown; message?: unknown; param?: unknown };
    };
    const error = body.error ?? {};
    return new GatewayError(
      response.status,
      typeof error.code === 'string' ? error.code : 'unknown',
      typeof error.message === 'string' ? error.message : response.statusText,
      typeof error.param === 'string' ? error.param : null,
      routing,
    );
  } catch {
    return new GatewayError(response.status, 'unknown', response.statusText, null, routing);
  }
}

/** Whether the gateway answers `/health`. */
export async function health(signal?: AbortSignal): Promise<boolean> {
  try {
    const response = await fetch('/health', { signal, cache: 'no-store' });
    return response.ok;
  } catch {
    return false;
  }
}

/** Every model a request may name, routes first. */
export async function listModels(signal?: AbortSignal): Promise<Model[]> {
  const response = await send(`${PLAYGROUND}/models`, { signal });
  const body = (await response.json()) as {
    data: { id: string; owned_by: string; speakmux?: { kinds?: string[] } }[];
  };
  return body.data.map((entry) => ({
    id: entry.id,
    ownedBy: entry.owned_by,
    isRoute: entry.owned_by === 'speakmux' && !entry.id.includes('/'),
    kinds: (entry.speakmux?.kinds ?? []).filter(
      (kind): kind is ModelKind => kind === 'stt' || kind === 'tts' || kind === 'agent',
    ),
  }));
}

/** What a speech request to a model may send as its voice. */
export interface Voices {
  /** The voices of each target: the model itself, or each target of a route. */
  groups: VoiceGroup[];
  /** The voice names of the settings file with a voice on a target the model reaches, sorted. */
  aliases: string[];
}

/** The voices of the text-to-speech model `model`, one group per target, and its voice names. */
export async function listVoices(model: string, signal?: AbortSignal): Promise<Voices> {
  const query = new URLSearchParams({ model });
  const response = await send(`${PLAYGROUND}/voices?${query.toString()}`, { signal });
  const body = (await response.json()) as {
    data: (Voice | { target: string; voices: Voice[] })[];
    aliases?: unknown;
  };
  const groups: VoiceGroup[] = [];
  const direct: Voice[] = [];
  for (const entry of body.data) {
    if ('target' in entry) {
      groups.push({ target: entry.target, voices: entry.voices.map(cleanVoice) });
    } else {
      direct.push(cleanVoice(entry));
    }
  }
  const aliases = Array.isArray(body.aliases)
    ? body.aliases.filter((name): name is string => typeof name === 'string')
    : [];
  return { groups: direct.length > 0 ? [{ target: model, voices: direct }] : groups, aliases };
}

function cleanVoice(voice: Voice): Voice {
  return { id: voice.id, name: voice.name || voice.id, languages: voice.languages ?? [] };
}

/** What a speech request sends. */
export interface SpeechRequest {
  model: string;
  input: string;
  voice: string;
  format?: string;
  speed?: number;
  instructions?: string;
  language?: string;
}

/** Speech and how it was routed. */
export interface SpeechResult {
  audio: Blob;
  routing: Routing;
}

/** The body that asks for `request`. */
export function speechBody(request: SpeechRequest): Record<string, unknown> {
  const body: Record<string, unknown> = {
    model: request.model,
    input: request.input,
    voice: request.voice,
  };
  if (request.format) body.response_format = request.format;
  if (request.speed !== undefined && request.speed !== 1) body.speed = request.speed;
  if (request.instructions) body.instructions = request.instructions;
  if (request.language) body.language = request.language;
  return body;
}

/** Speaks `request` through the gateway. */
export async function speak(request: SpeechRequest, signal?: AbortSignal): Promise<SpeechResult> {
  const response = await send(SPEECH, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(speechBody(request)),
    signal,
  });
  return { audio: await response.blob(), routing: parseRouting(response.headers) };
}

/** A word with its time in the clip. */
export interface Word {
  word: string;
  start: number;
  end: number;
}

/** A transcript and how it was routed. */
export interface TranscriptResult {
  text: string;
  /** The language the service gave, as it wrote it, or null. */
  language: string | null;
  /** The length of the clip in seconds, when the service said. */
  duration: number | null;
  words: Word[];
  routing: Routing;
}

/** What a transcription request sends. */
export interface TranscriptionRequest {
  model: string;
  file: Blob;
  fileName: string;
  language?: string;
  prompt?: string;
  /** Whether the time of each word is wanted. */
  words?: boolean;
  /**
   * What the model can tell beside the text; everything, when it is not
   * known. Without a wish for words the request asks for as much of it as
   * brings the language and the length of the clip along.
   */
  gives?: { segments: boolean; words: boolean };
}

/** How much a request asks for: the text alone, or with details and a kind of timing. */
type Detail = 'text' | 'segments' | 'words';

/** What a request asks for: words when they are wanted, else what the model gives. */
function detailOf({ words, gives, prompt }: TranscriptionRequest): Detail {
  if (words || (gives && !gives.segments && gives.words && !prompt)) return 'words';
  return gives && !gives.segments ? 'text' : 'segments';
}

/** The codes of a service that does not take the request as it was asked. */
const NOT_LIKE_THIS = ['unsupported_capability', 'invalid_request'];

/**
 * Transcribes a clip through the gateway, with the language and timings when
 * the model gives them. Not every service says what it gives, such as a
 * server of one's own: one that refuses details nobody wished for is asked
 * again for the text alone.
 */
export async function transcribe(
  request: TranscriptionRequest,
  signal?: AbortSignal,
): Promise<TranscriptResult> {
  const detail = detailOf(request);
  try {
    return await askFor(detail, request, signal);
  } catch (error) {
    const refused = error instanceof GatewayError && NOT_LIKE_THIS.includes(error.code);
    if (!refused || detail === 'text' || request.words) throw error;
    return askFor('text', request, signal);
  }
}

/** Sends one transcription request for `detail`. */
async function askFor(
  detail: Detail,
  request: TranscriptionRequest,
  signal?: AbortSignal,
): Promise<TranscriptResult> {
  const form = new FormData();
  form.append('file', request.file, request.fileName);
  form.append('model', request.model);
  form.append('response_format', detail === 'text' ? 'json' : 'verbose_json');
  if (request.language) form.append('language', request.language);
  if (request.prompt) form.append('prompt', request.prompt);
  if (detail === 'words') form.append('timestamp_granularities[]', 'word');
  const response = await send(`${PLAYGROUND}/transcriptions`, {
    method: 'POST',
    body: form,
    signal,
  });
  const body = (await response.json()) as {
    text?: unknown;
    language?: unknown;
    duration?: unknown;
    words?: unknown;
  };
  return {
    text: typeof body.text === 'string' ? body.text.trim() : '',
    language: typeof body.language === 'string' ? body.language : null,
    duration: typeof body.duration === 'number' ? body.duration : null,
    words: request.words && Array.isArray(body.words) ? body.words.filter(isWord) : [],
    routing: parseRouting(response.headers),
  };
}

function isWord(value: unknown): value is Word {
  if (typeof value !== 'object' || value === null) return false;
  const word = value as Record<string, unknown>;
  return (
    typeof word.word === 'string' && typeof word.start === 'number' && typeof word.end === 'number'
  );
}

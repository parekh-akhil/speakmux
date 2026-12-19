/**
 * A gateway for component tests: MSW answers the admin API in the shapes of
 * docs/api.md, the playground with the routing headers. `admin` holds what
 * the admin pages read; each test may change it, and `resetAdmin` puts it
 * back.
 */
import { http, HttpResponse } from 'msw';
import { setupServer } from 'msw/node';
import { encodeWav } from '../audio/wav';

const MODELS = {
  object: 'list',
  data: [
    { id: 'everyday-voice', object: 'model', owned_by: 'speakmux', speakmux: { kinds: ['tts'] } },
    {
      id: 'everyday-listening',
      object: 'model',
      owned_by: 'speakmux',
      speakmux: { kinds: ['stt'] },
    },
    {
      id: 'groq/canopylabs/orpheus-v1-english',
      object: 'model',
      owned_by: 'groq',
      speakmux: { kinds: ['tts'] },
    },
    {
      id: 'groq/whisper-large-v3-turbo',
      object: 'model',
      owned_by: 'groq',
      speakmux: { kinds: ['stt'] },
    },
  ],
};

const ROUTED = {
  'x-speakmux-provider': 'groq',
  'x-speakmux-latency-ms': '840',
};

function initialAdmin() {
  return {
    session: { set_up: true, signed_in: true },
    status: {
      version: '0.4.0',
      listen: '127.0.0.1:8080',
      started_at: 1_766_160_000,
      authentication: true,
      gateway_keys: 1,
      services: 1,
      routes: 2,
      checklist: [
        { id: 'add_service', done: true },
        { id: 'add_route', done: true },
        { id: 'protect_gateway', done: true },
      ],
    },
    services: [
      {
        name: 'groq',
        kind: 'groq',
        display_name: 'Groq',
        base_url: null,
        keys: ['GROQ_API_KEY'],
        strategy: 'ordered',
        models: [
          { id: 'groq/whisper-large-v3-turbo', side: 'stt' },
          { id: 'groq/canopylabs/orpheus-v1-english', side: 'tts' },
        ],
      },
    ],
    routes: [
      {
        name: 'everyday-listening',
        display_name: 'Everyday listening',
        kind: 'stt',
        deadline_ms: 30_000,
        retry: true,
        fallback: true,
        health: true,
        steps: [
          {
            deadline_ms: 20_000,
            strategy: 'ordered',
            targets: ['groq/whisper-large-v3-turbo', 'groq/whisper-large-v3'],
          },
        ],
      },
    ],
    health: { read_at: 1_766_160_600, routes: [] as unknown[] },
    problems: {
      file: '/srv/speakmux/config.toml',
      changed: false,
      problems: [] as unknown[],
      warnings: [] as unknown[],
      unset: [] as string[],
    },
  };
}

export let admin = initialAdmin();

export function resetAdmin() {
  admin = initialAdmin();
}

const handlers = [
  http.get('*/admin/api/session', () => HttpResponse.json(admin.session)),
  http.post('*/admin/api/sign-in', async ({ request }) => {
    const body = (await request.json()) as { password: string };
    if (body.password !== 'correct horse battery') {
      return HttpResponse.json(
        {
          error: {
            message: 'That password is not right.',
            type: 'invalid_request_error',
            param: 'password',
            code: 'wrong_password',
          },
        },
        { status: 401 },
      );
    }
    admin.session = { set_up: true, signed_in: true };
    return new HttpResponse(null, { status: 204 });
  }),
  http.post('*/admin/api/setup', () => {
    admin.session = { set_up: true, signed_in: true };
    return new HttpResponse(null, { status: 204 });
  }),
  http.post('*/admin/api/sign-out', () => {
    admin.session = { set_up: true, signed_in: false };
    return new HttpResponse(null, { status: 204 });
  }),
  http.get('*/admin/api/status', () => HttpResponse.json(admin.status)),
  http.get('*/admin/api/services', () => HttpResponse.json(admin.services)),
  http.get('*/admin/api/routes', () => HttpResponse.json(admin.routes)),
  http.get('*/admin/api/health', () => HttpResponse.json(admin.health)),
  http.get('*/admin/api/problems', () => HttpResponse.json(admin.problems)),
  http.get('*/health', () => HttpResponse.json({ status: 'ok' })),
  http.get('*/admin/api/playground/models', () => HttpResponse.json(MODELS)),
  http.get('*/admin/api/playground/voices', ({ request }) => {
    const model = new URL(request.url).searchParams.get('model');
    const voices = [
      { id: 'troy', name: 'Troy', languages: ['en'] },
      { id: 'hannah', name: 'Hannah', languages: ['en'] },
    ];
    return HttpResponse.json({
      object: 'list',
      data:
        model === 'everyday-voice'
          ? [{ target: 'groq/canopylabs/orpheus-v1-english', voices }]
          : voices,
    });
  }),
  http.post(
    '*/admin/api/playground/speech',
    () =>
      new HttpResponse(encodeWav(new Float32Array(24_000), 24_000), {
        headers: {
          ...ROUTED,
          'content-type': 'audio/wav',
          'x-speakmux-model': 'canopylabs/orpheus-v1-english',
          'x-speakmux-attempts':
            'deepgram/aura-2 provider_quota, groq/canopylabs/orpheus-v1-english ok',
        },
      }),
  ),
  http.post('*/admin/api/playground/transcriptions', () =>
    HttpResponse.json(
      { text: ' What is the weather in Mumbai today?', language: 'english', duration: 3.6 },
      {
        headers: {
          ...ROUTED,
          'x-speakmux-model': 'whisper-large-v3-turbo',
          'x-speakmux-attempts': 'groq/whisper-large-v3-turbo ok',
        },
      },
    ),
  ),
];

export const gateway = setupServer(...handlers);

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
    activity: {
      enabled: true,
      next_cursor: null as number | null,
      items: [
        {
          id: 7,
          at: 1_766_160_000,
          source: 'app',
          side: 'stt',
          model: 'everyday-listening',
          route: 'everyday-listening',
          service: 'groq',
          answered_model: 'whisper-large-v3-turbo',
          outcome: 'ok',
          status: 200,
          latency_ms: 840,
          audio_seconds: 90,
          characters: null,
          language: 'hi',
          cost_usd: 0.001,
          price_as_of: '2026-12-11',
          attempts: 2,
        },
        {
          id: 6,
          at: 1_766_150_000,
          source: 'playground',
          side: 'tts',
          model: 'groq/canopylabs/orpheus-v1-english',
          route: null,
          service: null,
          answered_model: null,
          outcome: 'provider_error',
          status: 502,
          latency_ms: 300,
          audio_seconds: null,
          characters: 42,
          language: null,
          cost_usd: null,
          price_as_of: null,
          attempts: 1,
        },
      ] as unknown[],
    },
    usage: {
      enabled: true,
      retention_days: 90,
      from: 1_763_568_000,
      to: 1_766_160_000,
      total: {
        requests: 4,
        failures: 1,
        audio_seconds: 180,
        characters: 42,
        mean_latency_ms: 660,
        cost_usd: 0.002,
        unpriced: 0,
      },
      by_service: [
        {
          service: 'groq',
          model: null,
          side: null,
          sums: {
            requests: 3,
            failures: 0,
            audio_seconds: 180,
            characters: 0,
            mean_latency_ms: 700,
            cost_usd: 0.002,
            unpriced: 0,
          },
        },
        {
          service: null,
          model: null,
          side: null,
          sums: {
            requests: 1,
            failures: 1,
            audio_seconds: 0,
            characters: 42,
            mean_latency_ms: 300,
            cost_usd: 0,
            unpriced: 0,
          },
        },
      ] as unknown[],
      by_model: [
        {
          service: 'groq',
          model: 'whisper-large-v3-turbo',
          side: 'stt',
          sums: {
            requests: 3,
            failures: 0,
            audio_seconds: 180,
            characters: 0,
            mean_latency_ms: 700,
            cost_usd: 0.002,
            unpriced: 0,
          },
        },
      ] as unknown[],
      by_day: [
        {
          start: 1_766_082_600,
          sums: {
            requests: 4,
            failures: 1,
            audio_seconds: 180,
            characters: 42,
            mean_latency_ms: 660,
            cost_usd: 0.002,
            unpriced: 0,
          },
        },
      ] as unknown[],
      prices_as_of: '2026-12-11' as string | null,
      dropped: 0,
    },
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
  http.get('*/admin/api/activity', () => HttpResponse.json(admin.activity)),
  http.get('*/admin/api/activity/:id', ({ params }) =>
    HttpResponse.json({
      request: (admin.activity.items as { id: number }[]).find(
        (item) => item.id === Number(params.id),
      ),
      attempts: [
        {
          target: 'busy/whisper-small',
          outcome: 'provider_quota',
          latency_ms: 12,
          provider_status: 429,
        },
        {
          target: 'groq/whisper-large-v3-turbo',
          outcome: 'ok',
          latency_ms: 820,
          provider_status: null,
        },
      ],
    }),
  ),
  http.get('*/admin/api/usage', () => HttpResponse.json(admin.usage)),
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

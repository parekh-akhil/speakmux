/**
 * A gateway for component tests: MSW answers the public API in the shapes
 * of docs/api.md, with the routing headers.
 */
import { http, HttpResponse } from 'msw';
import { setupServer } from 'msw/node';
import { encodeWav } from '../audio/wav';

export const MODELS = {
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

export const handlers = [
  http.get('*/health', () => HttpResponse.json({ status: 'ok' })),
  http.get('*/v1/models', () => HttpResponse.json(MODELS)),
  http.get('*/v1/audio/voices', ({ request }) => {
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
    '*/v1/audio/speech',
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
  http.post('*/v1/audio/transcriptions', () =>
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

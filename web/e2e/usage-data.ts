/**
 * Fixed answers of Activity and Usage for the screenshots, so that what
 * other tests send never changes a picture.
 */
const sums = (requests: number, failures: number, cost: number) => ({
  requests,
  failures,
  audio_seconds: requests * 45,
  characters: requests * 40,
  mean_latency_ms: 640,
  cost_usd: cost,
  unpriced: 0,
});

const DAY = 86_400;
const START = 1_797_465_600;

export const USAGE = {
  enabled: true,
  retention_days: 90,
  from: START,
  to: START + 7 * DAY,
  total: sums(120, 6, 0.0821),
  by_service: [
    { service: 'groq', model: null, side: null, sums: sums(96, 2, 0.0702) },
    { service: 'local', model: null, side: null, sums: sums(20, 0, 0.0119) },
    { service: null, model: null, side: null, sums: sums(4, 4, 0) },
  ],
  by_model: [
    { service: 'groq', model: 'whisper-large-v3-turbo', side: 'stt', sums: sums(70, 1, 0.035) },
    {
      service: 'groq',
      model: 'canopylabs/orpheus-v1-english',
      side: 'tts',
      sums: sums(26, 1, 0.0352),
    },
    { service: 'local', model: 'piper-en', side: 'tts', sums: sums(20, 0, 0.0119) },
  ],
  by_day: [12, 18, 9, 22, 25, 14, 20].map((requests, index) => ({
    start: START + index * DAY,
    sums: sums(requests, index % 3 === 0 ? 1 : 0, requests * 0.0007),
  })),
  prices_as_of: '2026-12-11',
  dropped: 0,
};

export const TODAY = { ...USAGE, total: sums(0, 0, 0), by_service: [], by_model: [], by_day: [] };

const item = (id: number, side: 'stt' | 'tts', ok: boolean, minutesAgo: number) => ({
  id,
  at: START + 7 * DAY - minutesAgo * 60,
  source: id % 2 === 0 ? 'playground' : 'app',
  side,
  model: side === 'stt' ? 'everyday-listening' : 'everyday-voice',
  route: side === 'stt' ? 'everyday-listening' : 'everyday-voice',
  service: ok ? 'groq' : null,
  answered_model: ok ? (side === 'stt' ? 'whisper-large-v3-turbo' : 'piper-en') : null,
  outcome: ok ? 'ok' : 'provider_quota',
  status: ok ? 200 : 429,
  latency_ms: ok ? 840 : 120,
  audio_seconds: side === 'stt' ? 12 : null,
  characters: side === 'tts' ? 36 : null,
  language: 'en',
  cost_usd: ok ? 0.00079 : null,
  price_as_of: ok ? '2026-12-11' : null,
  attempts: ok ? 1 : 2,
});

export const ACTIVITY = {
  enabled: true,
  next_cursor: 3,
  items: [
    item(8, 'stt', true, 2),
    item(7, 'tts', true, 9),
    item(6, 'stt', false, 15),
    item(5, 'tts', true, 31),
    item(4, 'stt', true, 64),
  ],
};

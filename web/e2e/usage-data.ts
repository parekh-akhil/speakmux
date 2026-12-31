/**
 * Fixed answers of Activity, Usage, Access keys and the two cards of telemetry
 * for the screenshots, so
 * that what other tests send never changes a picture.
 */
const sums = (requests: number, failures: number, cost: number) => ({
  requests,
  failures,
  audio_seconds: requests * 45,
  characters: requests * 40,
  mean_latency_ms: 640,
  cost_usd: cost,
  unpriced: 0,
  billed_usd: 0,
  billed: 0,
  spent_usd: cost,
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
  by_app: [
    { source: 'app', app: 'Kitchen radio', sums: sums(84, 2, 0.0574) },
    { source: 'playground', app: null, sums: sums(30, 0, 0.0219) },
    { source: 'app', app: 'Old website', sums: sums(6, 4, 0.0028) },
  ],
  passed: [
    { service: 'groq', app: 'Kitchen radio', calls: 14, failures: 1, bytes_in: 0, bytes_out: 0 },
  ],
  by_day: [12, 18, 9, 22, 25, 14, 20].map((requests, index) => ({
    start: START + index * DAY,
    sums: sums(requests, index % 3 === 0 ? 1 : 0, requests * 0.0007),
  })),
  prices_as_of: '2026-12-11',
  dropped: 0,
  inr_per_usd: 92.37,
  default_inr_per_usd: 92.37,
};

export const TODAY = {
  ...USAGE,
  total: sums(0, 0, 0),
  by_service: [],
  by_model: [],
  by_app: [],
  passed: [],
  by_day: [],
};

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
  app: id % 2 === 0 ? null : 'Kitchen radio',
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

/** The access keys the pictures show: one in use, one turned off. */
export const ACCESS_KEYS = {
  required: false,
  may_turn_off: true,
  file_keys: [],
  keys: [
    {
      id: 1,
      name: 'Kitchen radio',
      last_four: '7f3a',
      created_at: 1_766_000_000,
      last_used_at: 1_766_150_000,
      on: true,
      pass_through: true,
    },
    {
      id: 2,
      name: 'Old website',
      last_four: 'c41d',
      created_at: 1_765_000_000,
      last_used_at: null,
      on: false,
      pass_through: false,
    },
  ],
};

/** One cloned voice, and the service that made it. */
export const CLONED_VOICES = {
  services: [
    {
      name: 'gnani',
      model: 'gnani/vachana-vc-v1',
      min_seconds: 5,
      max_seconds: 30,
      formats: ['wav', 'mp3'],
    },
  ],
  voices: [
    {
      id: 1,
      name: 'Asha',
      service: 'gnani',
      model: 'gnani/vachana-vc-v1',
      created_at: 1_766_160_000,
    },
  ],
};

/** Monitoring that is on, with everything its card can show. */
export const METRICS = {
  enabled: true,
  path: '/metrics',
  key: 'secret:METRICS_KEY',
  otlp: {
    endpoint: 'https://collector.monitoring.example.com:4318/a/longer/path',
    interval_seconds: 60,
    temporality: 'cumulative',
    headers: ['api-key'],
    arrived_at: 1_766_150_000,
    problem: 'it answered with status 401',
  },
};

/** The usage counts of a version that has an address to send to. */
export const TELEMETRY = {
  enabled: true,
  decided: true,
  held: 'do_not_track',
  report: {
    format: 1,
    week: '2027-01-04',
    once: '0000000000000000',
    version: '0.2.0',
    system: 'linux',
    processor: 'x86_64',
    docker: true,
    local_speech: true,
    providers: ['deepgram', 'gemini', 'gnani', 'groq', 'openai', 'openai_compatible'],
    stt: '1000-9999',
    tts: '100-999',
    live: '10-99',
  },
  next: null,
  sent: { week: '2026-12-28', at: 1_766_150_000, report: '{ "format": 1 }' },
};

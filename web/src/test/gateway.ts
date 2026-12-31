/**
 * A gateway for component tests: MSW answers the admin API in the shapes of
 * docs/api.md, the playground with the routing headers. `admin` holds what
 * the admin pages read; each test may change it, and `resetAdmin` puts it
 * back.
 */
import { http, HttpResponse } from 'msw';
import { setupServer } from 'msw/node';
import { encodeWav } from '../audio/wav';
import { access, accessHandlers, resetAccess } from './access';
import { clonedVoiceHandlers, resetClonedVoices } from './clonedVoices';
import { localModelHandlers, resetLocalModels } from './localModels';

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
        base_url: null as string | null,
        keys: [
          {
            key: 'env:GROQ_API_KEY',
            name: 'GROQ_API_KEY',
            source: 'env',
            on: true,
            set: true,
            last_four: 'k9Qz',
            added_at: null,
            test: { result: 'works', message: null, tested_at: 1_766_160_000 },
          },
        ] as ServiceKeyShape[],
        proxy: null as string | null,
        passthrough: 'off' as 'off' | 'speech' | 'all',
        strategy: 'ordered',
        models: [
          {
            id: 'whisper-large-v3-turbo',
            side: 'stt',
            formats: [] as string[],
            segments: true,
            words: true,
            clips: true,
            live: false,
            streams: false,
          },
          {
            id: 'canopylabs/orpheus-v1-english',
            side: 'tts',
            formats: ['wav'],
            segments: false,
            words: false,
            clips: false,
            live: false,
            streams: false,
          },
        ],
      },
    ],
    proxies: {
      proxies: [] as ProxyShape[],
      network: null as string | null,
      environment: [] as string[],
    },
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
        default_voice: null as string | null,
        default_language: null as string | null,
        languages: {} as Record<string, string>,
        formats: [] as string[],
        segments: true,
        words: 'all' as 'all' | 'some' | 'none',
        clips: true,
        live: false,
      },
      {
        name: 'everyday-voice',
        display_name: null as string | null,
        kind: 'tts',
        deadline_ms: 30_000,
        retry: true,
        fallback: true,
        health: true,
        steps: [
          {
            deadline_ms: 20_000,
            strategy: 'ordered',
            targets: ['groq/canopylabs/orpheus-v1-english', 'deepgram/aura-2'],
          },
        ],
        default_voice: 'narrator' as string | null,
        default_language: 'en' as string | null,
        languages: { hi: 'indian-voice' } as Record<string, string>,
        formats: [] as string[],
        segments: false,
        words: 'none' as 'all' | 'some' | 'none',
        clips: false,
        live: false,
      },
    ],
    voices: {
      enabled: true,
      aliases: [
        {
          name: 'narrator',
          display_name: 'Narrator' as string | null,
          voices: [
            {
              target: 'groq/canopylabs/orpheus-v1-english',
              voice: 'troy',
              languages: {} as Record<string, string>,
            },
          ],
        },
      ],
      language: {
        detect: true,
        enforce: false,
        min_share_percent: 60,
        scripts: { Devanagari: 'hi', Gujarati: 'gu' } as Record<string, string>,
      },
    },
    health: { read_at: 1_766_160_600, routes: [] as unknown[] },
    telemetry: {
      enabled: false,
      decided: false,
      held: 'no_address' as string | null,
      report: {
        format: 1,
        week: '2027-01-04',
        once: '0000000000000000',
        version: '0.2.0',
        system: 'linux',
        processor: 'x86_64',
        docker: false,
        local_speech: false,
        providers: ['groq'],
        stt: '10-99',
        tts: '1-9',
        live: '0',
      },
      next: null as Record<string, unknown> | null,
      sent: null as Record<string, unknown> | null,
    },
    metrics: {
      enabled: false,
      path: '/metrics',
      key: null as string | null,
      otlp: null as Record<string, unknown> | null,
    },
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
        billed_usd: 0,
        billed: 0,
        spent_usd: 0.002,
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
            billed_usd: 0,
            billed: 0,
            spent_usd: 0.002,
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
            billed_usd: 0,
            billed: 0,
            spent_usd: 0,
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
            billed_usd: 0,
            billed: 0,
            spent_usd: 0.002,
          },
        },
      ] as unknown[],
      by_app: [] as unknown[],
      passed: [] as unknown[],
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
            billed_usd: 0,
            billed: 0,
            spent_usd: 0.002,
          },
        },
      ] as unknown[],
      prices_as_of: '2026-12-11' as string | null,
      dropped: 0,
      openai_billed: null as Record<string, unknown> | null,
      inr_per_usd: 92.37,
      default_inr_per_usd: 92.37,
    },
    config: {
      file: '/srv/speakmux/config.toml',
      version: 'v1',
      running_version: 'v1',
      applied: true,
      can_change: true,
      backups: 0,
    },
    /** Every batch of changes saved, in order. */
    saved: [] as unknown[][],
    problems: {
      file: '/srv/speakmux/config.toml',
      changed: false,
      problems: [] as unknown[],
      warnings: [] as unknown[],
      unset: [] as string[],
    },
  };
}

interface ProxyShape {
  name: string;
  url: string;
  has_username: boolean;
  password: string | null;
  password_in_clear: boolean;
}

interface ServiceKeyShape {
  key: string;
  name: string;
  source: string;
  on: boolean;
  set: boolean;
  last_four: string | null;
  added_at: number | null;
  test: { result: string; message: string | null; tested_at: number } | null;
  models?: {
    read_at: number;
    per_key: boolean;
    models: { id: string; side: string | null; voices: string[] }[];
  } | null;
  reads_billing?: boolean | null;
  proxy?: string | null;
}

/** The models the fake Groq lists for a key that works. */
const GROQ_KEY_MODELS = [
  { id: 'whisper-large-v3-turbo', side: 'stt', voices: [] as string[] },
  { id: 'canopylabs/orpheus-v1-english', side: 'tts', voices: [] as string[] },
];

export let admin = initialAdmin();

/** The models each kind's manifest lists, by side, as `GET /kinds` gives them. */
const KIND_MODELS: Record<string, { id: string; side: string }[]> = {
  groq: [
    { id: 'whisper-large-v3', side: 'stt' },
    { id: 'whisper-large-v3-turbo', side: 'stt' },
    { id: 'canopylabs/orpheus-v1-english', side: 'tts' },
  ],
};

/** The answer of a save, undo or reload: a new version, as the gateway gives it. */
function applied(backups: number) {
  const number = Number(admin.config.version.slice(1)) + 1;
  admin.config = {
    ...admin.config,
    version: `v${number}`,
    running_version: `v${number}`,
    applied: true,
    backups,
  };
  return HttpResponse.json({ version: admin.config.version, restart_needed: [], backups });
}

/** Makes one change to `admin`, as the gateway would to its file. */
function make(change: Record<string, unknown>) {
  const service = admin.services.find((found) => found.name === change.service);
  const route = admin.routes.find((found) => found.name === change.route);
  switch (change.op) {
    case 'add_service': {
      const key = change.key as Record<string, unknown> | null;
      const secret = key?.new_secret as { name: string } | undefined;
      const name = secret?.name ?? (key?.env as string);
      admin.services.push({
        name: change.name as string,
        kind: change.kind as string,
        display_name: (change.display_name as string | null) ?? (change.name as string),
        base_url: (change.base_url as string | null) ?? null,
        keys: (key === null ? [] : [key]).map(() => ({
          key: `${secret ? 'secret' : 'env'}:${name}`,
          name,
          source: secret ? 'secret' : 'env',
          on: true,
          set: true,
          last_four: null,
          added_at: 1_766_160_000,
          test: null,
        })),
        proxy: null,
        passthrough: 'off',
        strategy: 'ordered',
        models: [],
      });
      break;
    }
    case 'add_key': {
      const key = change.key as Record<string, unknown>;
      const secret = key.new_secret as { name: string } | undefined;
      const name = secret?.name ?? (key.secret as string | undefined) ?? (key.env as string);
      const source = key.env ? 'env' : 'secret';
      const existing = service?.keys.find((found) => found.name === name);
      if (existing) existing.on = true;
      else
        service?.keys.push({
          key: `${source}:${name}`,
          name,
          source,
          on: true,
          set: true,
          last_four: secret ? 'zq42' : null,
          added_at: 1_766_160_000,
          test: null,
        });
      break;
    }
    case 'service_passthrough': {
      if (service) service.passthrough = change.passthrough as 'off' | 'speech' | 'all';
      break;
    }
    case 'remove_key': {
      const key = service?.keys.find((found) => found.key === change.key);
      if (key) key.on = false;
      break;
    }
    case 'add_proxy': {
      const password = change.password as Record<string, unknown> | null;
      admin.proxies.proxies.push({
        name: change.name as string,
        url: change.url as string,
        has_username: change.username != null,
        password: password
          ? 'env' in password
            ? `env:${password.env as string}`
            : `secret:${(password.new_secret as { name: string }).name}`
          : null,
        password_in_clear: password !== null,
      });
      break;
    }
    case 'proxy_address': {
      const proxy = admin.proxies.proxies.find((found) => found.name === change.name);
      if (proxy) proxy.url = change.url as string;
      break;
    }
    case 'proxy_sign_in': {
      const proxy = admin.proxies.proxies.find((found) => found.name === change.name);
      if (proxy) {
        proxy.has_username = change.username != null;
        if (change.password == null) proxy.password = null;
      }
      break;
    }
    case 'remove_proxy':
      admin.proxies.proxies = admin.proxies.proxies.filter((proxy) => proxy.name !== change.name);
      break;
    case 'network_proxy':
      admin.proxies.network = (change.proxy as string | null) ?? null;
      break;
    case 'service_proxy':
      if (service) service.proxy = (change.proxy as string | null) ?? null;
      break;
    case 'key_proxy': {
      const key = service?.keys.find((found) => found.key === change.key);
      if (key) key.proxy = (change.proxy as string | null) ?? null;
      break;
    }
    case 'service_display_name':
      if (service) service.display_name = change.display_name as string;
      break;
    case 'switch':
      if (route) (route as Record<string, unknown>)[change.switch as string] = change.on;
      break;
    case 'add_target': {
      route?.steps[change.step as number]?.targets.push(change.target as string);
      break;
    }
    case 'replace_target': {
      const targets = route?.steps[change.step as number]?.targets;
      if (targets) targets[change.place as number] = change.to as string;
      break;
    }
    case 'service_models': {
      if (!service) break;
      const side = change.side as string;
      const chosen =
        (change.models as string[] | null) ??
        (KIND_MODELS[service.kind] ?? [])
          .filter((model) => model.side === side)
          .map(({ id }) => id);
      service.models = [
        ...service.models.filter((model) => model.side !== side),
        ...chosen.map((id) => ({
          id,
          side,
          formats: [] as string[],
          segments: side === 'stt',
          words: side === 'stt',
          clips: side === 'stt',
          live: false,
          streams: false,
        })),
      ];
      break;
    }
    case 'move_target': {
      const targets = route?.steps[change.step as number]?.targets;
      if (targets) {
        const [moved] = targets.splice(change.from as number, 1);
        if (moved) targets.splice(change.to as number, 0, moved);
      }
      break;
    }
    case 'add_route':
      admin.routes.push({
        name: change.name as string,
        display_name: null,
        kind: change.side as string,
        deadline_ms: 30_000,
        retry: true,
        fallback: true,
        health: true,
        steps: [
          { deadline_ms: 30_000, strategy: 'ordered', targets: [...(change.targets as string[])] },
        ],
        default_voice: null,
        default_language: null,
        languages: {},
        formats: [],
        segments: change.side === 'stt',
        words: change.side === 'stt' ? 'all' : 'none',
        clips: change.side === 'stt',
        live: false,
      });
      break;
    case 'route_display_name':
      if (route) route.display_name = change.display_name as string;
      break;
    case 'route_voice':
      if (route) route.default_voice = (change.voice as string | null) ?? null;
      break;
    case 'route_language':
      if (route) route.default_language = (change.language as string | null) ?? null;
      break;
    case 'add_alias':
      admin.voices.aliases.push({
        name: change.name as string,
        display_name: (change.display_name as string | null) ?? null,
        voices: (change.voices as { target: string; voice: string }[]).map((voice) => ({
          ...voice,
          languages: {},
        })),
      });
      break;
    case 'remove_alias':
      admin.voices.aliases = admin.voices.aliases.filter((alias) => alias.name !== change.name);
      break;
    case 'rename_alias': {
      const alias = admin.voices.aliases.find((found) => found.name === change.from);
      if (alias) alias.name = change.to as string;
      for (const each of admin.routes) {
        if (each.default_voice === change.from) each.default_voice = change.to as string;
      }
      break;
    }
    case 'alias_display_name': {
      const alias = admin.voices.aliases.find((found) => found.name === change.alias);
      if (alias) alias.display_name = (change.display_name as string | null) ?? null;
      break;
    }
    case 'alias_voice': {
      const alias = admin.voices.aliases.find((found) => found.name === change.alias);
      if (!alias) break;
      const voice = (change.voice as string | null) ?? null;
      alias.voices = alias.voices.filter((entry) => entry.target !== change.target);
      if (voice !== null) {
        alias.voices.push({ target: change.target as string, voice, languages: {} });
      }
      break;
    }
    case 'language':
      admin.voices.language[change.switch as 'detect' | 'enforce'] = change.on as boolean;
      break;
    case 'require_keys':
      access.required = change.on as boolean;
      admin.status.authentication = change.on as boolean;
      break;
    case 'metrics':
      admin.metrics.enabled = change.on as boolean;
      break;
    case 'telemetry':
      admin.telemetry.enabled = change.on as boolean;
      admin.telemetry.decided = true;
      break;
    case 'usage_rate':
      admin.usage.inr_per_usd =
        (change.inr_per_usd as number | null) ?? admin.usage.default_inr_per_usd;
      break;
  }
}

export function resetAdmin() {
  admin = initialAdmin();
  resetAccess();
  resetClonedVoices();
  resetLocalModels();
}

const handlers = [
  ...accessHandlers,
  ...clonedVoiceHandlers,
  ...localModelHandlers,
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
  http.get('*/admin/api/proxies', () => HttpResponse.json(admin.proxies)),
  http.get('*/admin/api/routes', () => HttpResponse.json(admin.routes)),
  http.get('*/admin/api/voices', () => HttpResponse.json(admin.voices)),
  http.get('*/admin/api/health', () => HttpResponse.json(admin.health)),
  http.get('*/admin/api/metrics', () => HttpResponse.json(admin.metrics)),
  http.get('*/admin/api/telemetry', () => HttpResponse.json(admin.telemetry)),
  http.get('*/admin/api/problems', () => HttpResponse.json(admin.problems)),
  http.get('*/admin/api/config', () => HttpResponse.json(admin.config)),
  http.get('*/admin/api/kinds', () =>
    HttpResponse.json([
      {
        kind: 'deepgram',
        name: 'Deepgram',
        needs_base_url: false,
        needs_key: true,
        stt: true,
        tts: true,
        models: [
          { id: 'nova-3', side: 'stt' },
          { id: 'aura-2', side: 'tts' },
        ],
        lists_per_key: true,
      },
      {
        kind: 'gemini',
        name: 'Gemini API',
        needs_base_url: false,
        needs_key: true,
        stt: true,
        tts: true,
        models: [
          { id: 'gemini-3.5-transcribe', side: 'stt' },
          { id: 'gemini-3.8-flash-tts', side: 'tts' },
        ],
        lists_per_key: false,
      },
      {
        kind: 'groq',
        name: 'Groq',
        needs_base_url: false,
        needs_key: true,
        stt: true,
        tts: true,
        models: [
          { id: 'whisper-large-v3', side: 'stt' },
          { id: 'whisper-large-v3-turbo', side: 'stt' },
          { id: 'canopylabs/orpheus-v1-english', side: 'tts' },
        ],
        lists_per_key: true,
      },
      {
        kind: 'local',
        name: 'This computer',
        needs_base_url: false,
        needs_key: false,
        stt: true,
        tts: false,
        models: [{ id: 'whisper-turbo', side: 'stt' }],
        lists_per_key: true,
      },
      {
        kind: 'openai_compatible',
        name: 'An OpenAI-compatible server',
        needs_base_url: true,
        needs_key: true,
        stt: true,
        tts: true,
        models: [],
        lists_per_key: true,
      },
    ]),
  ),
  http.post('*/admin/api/config/changes', async ({ request }) => {
    const body = (await request.json()) as {
      version: string;
      changes: Record<string, unknown>[];
    };
    if (body.version !== admin.config.running_version) {
      return HttpResponse.json(
        {
          error: {
            message: 'the configuration file has changed since the page read it',
            type: 'invalid_request_error',
            param: null,
            code: 'config_changed',
          },
          version: admin.config.version,
        },
        { status: 409 },
      );
    }
    const removesLast = body.changes.some(
      (change) =>
        change.op === 'remove_service' &&
        admin.routes.some((route) =>
          route.steps.some((step) =>
            step.targets.some((target) => target.startsWith(`${change.name as string}/`)),
          ),
        ),
    );
    if (removesLast) {
      return HttpResponse.json(
        {
          error: {
            message:
              'config.toml: chain `everyday-listening` names provider `groq`, which is not configured',
            type: 'invalid_request_error',
            param: null,
            code: 'config_has_problems',
          },
          problems: [
            'config.toml: chain `everyday-listening` names provider `groq`, which is not configured',
          ],
        },
        { status: 422 },
      );
    }
    admin.saved.push(body.changes);
    body.changes.forEach(make);
    return applied(admin.config.backups + 1);
  }),
  http.post('*/admin/api/config/undo', () => applied(Math.max(admin.config.backups - 1, 0))),
  http.post('*/admin/api/config/reload', () => applied(admin.config.backups)),
  http.post('*/admin/api/keys/test', async ({ request }) => {
    const asked = (await request.json()) as Record<string, unknown>;
    const body = JSON.stringify(asked);
    const works = !body.includes('bad');
    const models = works
      ? { read_at: 1_766_160_600, per_key: true, models: GROQ_KEY_MODELS }
      : null;
    const tested = {
      result: works ? 'works' : 'rejected',
      message: works ? null : 'Invalid API Key',
      tested_at: 1_766_160_600,
    };
    const key = admin.services
      .find((service) => service.name === asked.service)
      ?.keys.find((found) => found.key === asked.key);
    if (key) {
      key.test = tested;
      key.models = models;
    }
    return HttpResponse.json({ ...tested, models });
  }),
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

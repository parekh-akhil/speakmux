/**
 * The client of the admin API (`/admin/api/`), typed by the types generated
 * from its OpenAPI description (`admin.d.ts`, written by `npm run gen:api`).
 * Every request goes to the page's own origin with the session cookie, and
 * carries `X-Speakmux-Request: 1`, without which the gateway refuses a
 * change. A failure becomes a `GatewayError` with the gateway's code.
 */
import createClient from 'openapi-fetch';
import { infiniteQueryOptions, queryOptions, useQuery } from '@tanstack/react-query';
import type { components, paths } from './admin.d';
import { GatewayError } from './gateway';

type Schemas = components['schemas'];
export type SessionState = Schemas['SessionState'];
export type Status = Schemas['Status'];
export type Service = Schemas['Service'];
export type Route = Schemas['Route'];
export type Health = Schemas['Health'];
export type TargetHealth = Schemas['TargetHealth'];
export type Problems = Schemas['Problems'];
export type ActivityItem = Schemas['ActivityItem'];
export type Usage = Schemas['Usage'];
export type MetricsSettings = Schemas['MetricsSettings'];
export type TelemetrySettings = Schemas['TelemetrySettings'];
export type UsageGroup = Schemas['UsageGroup'];
export type UsageApp = Schemas['UsageApp'];
export type UsageSums = Schemas['UsageSums'];
export type OpenAiBilled = Schemas['OpenAiBilled'];
export type ServiceKey = Schemas['ServiceKey'];
export type Change = Schemas['ChangeBody'];
export type KeyBody = Schemas['KeyBody'];
export type KeyToTest = Schemas['KeyToTest'];
export type KeyTested = Schemas['KeyTested'];
export type KeyModels = Schemas['KeyModels'];
export type Applied = Schemas['Applied'];
export type Kind = Schemas['Kind'];
export type VoiceSettings = Schemas['VoiceSettings'];
export type ProxySettings = Schemas['ProxySettings'];
export type ProxyItem = Schemas['ProxyItem'];
export type AliasItem = Schemas['AliasItem'];
export type LocalModel = Schemas['LocalModel'];
export type LocalModelList = Schemas['LocalModelList'];
export type LanguageSettings = Schemas['LanguageSettings'];

const client = createClient<paths>({
  baseUrl: typeof window === 'undefined' ? '' : window.location.origin,
  headers: { 'X-Speakmux-Request': '1' },
  credentials: 'same-origin',
  cache: 'no-store',
  // Look fetch up on each call, not once: tests and extensions may wrap it
  // after this module loads.
  fetch: (request: Request) => globalThis.fetch(request),
});

interface Answer<T> {
  data?: T;
  error?: unknown;
  response: Response;
}

/** The data of `answer`, or the error it carries as a `GatewayError`. */
async function unwrap<T>(answer: Promise<Answer<T>>): Promise<T> {
  let found: Answer<T>;
  try {
    found = await answer;
  } catch (cause) {
    if (cause instanceof DOMException && cause.name === 'AbortError') throw cause;
    throw new GatewayError(0, 'network', 'The gateway did not answer.');
  }
  if (found.response.ok) return found.data as T;
  const body = (found.error ?? {}) as {
    error?: { code?: unknown; message?: unknown; param?: unknown };
    problems?: unknown;
    version?: unknown;
  };
  const error = body.error ?? {};
  const thrown = new GatewayError(
    found.response.status,
    typeof error.code === 'string' ? error.code : 'unknown',
    typeof error.message === 'string' ? error.message : found.response.statusText,
    typeof error.param === 'string' ? error.param : null,
  );
  if (Array.isArray(body.problems)) {
    thrown.problems = body.problems.filter((line): line is string => typeof line === 'string');
  }
  if (typeof body.version === 'string') thrown.version = body.version;
  throw thrown;
}

/** The seconds an answer asks to wait before the next try, when it says. */
export function retryAfter(error: unknown): number | null {
  return error instanceof GatewayError && error.code === 'too_many_tries'
    ? (error.retryAfter ?? null)
    : null;
}

/** Whether the admin password is set and whether this browser is signed in. */
export const sessionQuery = queryOptions({
  queryKey: ['session'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/session', { signal })),
  staleTime: 30_000,
});

/** Sets the admin password with the setup code; the browser is then signed in. */
export async function setUp(code: string, password: string): Promise<void> {
  await unwrapEmpty(client.POST('/admin/api/setup', { body: { code, password } }));
}

/** Signs in with the admin password. */
export async function signIn(password: string): Promise<void> {
  await unwrapEmpty(client.POST('/admin/api/sign-in', { body: { password } }));
}

/** Signs out. */
export async function signOut(): Promise<void> {
  await unwrapEmpty(client.POST('/admin/api/sign-out'));
}

/** An answer with no body: 204, or an error. */
async function unwrapEmpty(answer: Promise<Answer<unknown>>): Promise<void> {
  let found: Answer<unknown>;
  try {
    found = await answer;
  } catch (cause) {
    if (cause instanceof DOMException && cause.name === 'AbortError') throw cause;
    throw new GatewayError(0, 'network', 'The gateway did not answer.');
  }
  if (found.response.ok) return;
  const wait = Number(found.response.headers.get('retry-after'));
  await unwrap(Promise.resolve(found)).catch((error: unknown) => {
    if (error instanceof GatewayError && Number.isFinite(wait) && wait > 0) {
      error.retryAfter = wait;
    }
    throw error;
  });
}

/** How often the page reads the health of the targets again. */
const LIVE_MS = 10_000;

export const statusQuery = queryOptions({
  queryKey: ['admin', 'status'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/status', { signal })),
  staleTime: 30_000,
});

export const servicesQuery = queryOptions({
  queryKey: ['admin', 'services'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/services', { signal })),
  staleTime: 30_000,
});

export const routesQuery = queryOptions({
  queryKey: ['admin', 'routes'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/routes', { signal })),
  staleTime: 30_000,
});

/** The voice aliases and the language settings. */
export const voicesQuery = queryOptions({
  queryKey: ['admin', 'voices'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/voices', { signal })),
  staleTime: 30_000,
});

/** The outbound proxies and what every call goes through. */
export const proxiesQuery = queryOptions({
  queryKey: ['admin', 'proxies'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/proxies', { signal })),
  staleTime: 30_000,
});

export const healthQuery = queryOptions({
  queryKey: ['admin', 'health'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/health', { signal })),
  refetchInterval: LIVE_MS,
  refetchIntervalInBackground: false,
});

/** The owner's own monitoring. */
export const metricsQuery = queryOptions({
  queryKey: ['admin', 'metrics'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/metrics', { signal })),
  refetchInterval: LIVE_MS * 3,
  refetchIntervalInBackground: false,
});

/** The usage counts for the speakmux project. */
export const telemetryQuery = queryOptions({
  queryKey: ['admin', 'telemetry'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/telemetry', { signal })),
  staleTime: 30_000,
});

export const problemsQuery = queryOptions({
  queryKey: ['admin', 'problems'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/problems', { signal })),
  refetchInterval: LIVE_MS * 3,
  refetchIntervalInBackground: false,
});

/**
 * Whether this browser is signed in, as last read. Admin queries pass it as
 * `enabled`, so none asks the gateway once the session has ended.
 */
export function useSignedIn(): boolean {
  return useQuery(sessionQuery).data?.signed_in === true;
}

/** The seconds since 1970 now. */
function now(): number {
  return Math.floor(Date.now() / 1000);
}

/** The reader's offset from UTC, in minutes east. */
function offsetMinutes(): number {
  return -new Date().getTimezoneOffset();
}

/** What Activity shows: requests of the last `range` seconds. */
export interface ActivityFilters {
  range: number;
  side: 'stt' | 'tts' | null;
  outcome: 'ok' | 'failed' | null;
  /** Only the requests of the app of this name. */
  app: string | null;
}

/** Activity, a page of 50 at a time, the newest first. */
export function activityQuery(filters: ActivityFilters) {
  return infiniteQueryOptions({
    queryKey: ['admin', 'activity', filters],
    queryFn: ({ pageParam, signal }) =>
      unwrap(
        client.GET('/admin/api/activity', {
          params: {
            query: {
              from: now() - filters.range,
              ...(filters.side ? { side: filters.side } : {}),
              ...(filters.outcome ? { outcome: filters.outcome } : {}),
              ...(filters.app ? { app: filters.app } : {}),
              ...(pageParam === null ? {} : { cursor: pageParam }),
            },
          },
          signal,
        }),
      ),
    initialPageParam: null as number | null,
    getNextPageParam: (last) => last.next_cursor ?? undefined,
  });
}

/** One request with its attempts. */
export function activityDetailQuery(id: number) {
  return queryOptions({
    queryKey: ['admin', 'activity', 'detail', id],
    queryFn: ({ signal }) =>
      unwrap(client.GET('/admin/api/activity/{id}', { params: { path: { id } }, signal })),
    staleTime: Infinity,
  });
}

/** The sums of the last `days` days, with days on the reader's clock. */
export function usageQuery(days: number) {
  return queryOptions({
    queryKey: ['admin', 'usage', days],
    queryFn: ({ signal }) =>
      unwrap(
        client.GET('/admin/api/usage', {
          params: { query: { from: now() - days * 86_400, offset_minutes: offsetMinutes() } },
          signal,
        }),
      ),
    staleTime: 30_000,
  });
}

/** The sums of today, from the reader's last midnight. */
export const todayQuery = queryOptions({
  queryKey: ['admin', 'usage', 'today'],
  queryFn: ({ signal }) => {
    const midnight = new Date();
    midnight.setHours(0, 0, 0, 0);
    return unwrap(
      client.GET('/admin/api/usage', {
        params: {
          query: {
            from: Math.floor(midnight.getTime() / 1000),
            offset_minutes: offsetMinutes(),
          },
        },
        signal,
      }),
    );
  },
  refetchInterval: LIVE_MS * 3,
  refetchIntervalInBackground: false,
});

/** The address of the CSV of the last `days` days. */
export function usageCsvHref(days: number): string {
  return `/admin/api/usage.csv?from=${now() - days * 86_400}`;
}

/** The settings file: its version, whether it runs as it is, and Undo. */
export const configQuery = queryOptions({
  queryKey: ['admin', 'config'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/config', { signal })),
  staleTime: 10_000,
});

/** The kinds of service the gateway can add. */
export const kindsQuery = queryOptions({
  queryKey: ['admin', 'kinds'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/kinds', { signal })),
  staleTime: Infinity,
});

/** How often a download under way is looked at. */
const DOWNLOAD_MS = 1_000;

/** The speech models for this computer; looked at often while one comes. */
export const localModelsQuery = queryOptions({
  queryKey: ['admin', 'local-models'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/local-models', { signal })),
  refetchInterval: (query) =>
    query.state.data?.models.some((model) => isComing(model)) ? DOWNLOAD_MS : false,
  refetchIntervalInBackground: false,
});

/** Whether a download of `model` is under way or waits for its turn. */
export function isComing(model: LocalModel): boolean {
  return ['waiting', 'downloading', 'unpacking'].includes(model.state);
}

/** Downloads `model`, whose licence its owner was shown and agreed to. */
export async function downloadLocalModel(model: LocalModel): Promise<void> {
  await unwrapEmpty(
    client.POST('/admin/api/local-models/{name}/download', {
      params: { path: { name: model.name } },
      body: { license: model.license.name },
    }),
  );
}

/** Removes a model, or stops its download and deletes what came of it. */
export async function removeLocalModel(name: string): Promise<void> {
  await unwrapEmpty(
    client.DELETE('/admin/api/local-models/{name}', { params: { path: { name } } }),
  );
}

/** Saves `changes` to the settings file at `version` and applies them. */
export function saveChanges(version: string, changes: Change[]): Promise<Applied> {
  return unwrap(client.POST('/admin/api/config/changes', { body: { version, changes } }));
}

/** Applies the settings file as it is on disk, after a hand edit. */
export function reloadSettings(): Promise<Applied> {
  return unwrap(client.POST('/admin/api/config/reload'));
}

/** Goes back to the settings before the last save, from `version`. */
export function undoSettings(version: string): Promise<Applied> {
  return unwrap(client.POST('/admin/api/config/undo', { body: { version } }));
}

/** Tests a key with a call that costs nothing. */
export function testKey(key: KeyToTest): Promise<KeyTested> {
  return unwrap(client.POST('/admin/api/keys/test', { body: key }));
}

export type ClonedVoice = Schemas['ClonedVoiceItem'];
export type CloningService = Schemas['CloningService'];

/** The voices made from a recording, and the services that can make one. */
export const clonedVoicesQuery = queryOptions({
  queryKey: ['admin', 'cloned-voices'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/cloned-voices', { signal })),
  staleTime: 10_000,
});

/**
 * Makes a voice from the recording `file`, of someone who agreed to it: call
 * it only after the page asked. The gateway sends the recording to `service`
 * and does not keep it.
 */
export function cloneVoice(voice: {
  name: string;
  service: string;
  file: Blob;
  fileName: string;
}): Promise<ClonedVoice> {
  const { name, service, file, fileName } = voice;
  const form = new FormData();
  form.append('name', name);
  form.append('service', service);
  form.append('speaker_agreed', 'true');
  form.append('file', file, fileName);
  return unwrap(
    client.POST('/admin/api/cloned-voices', {
      // The types know a file as text only, so the form is written here.
      body: { name, service, speaker_agreed: true, file: '' },
      bodySerializer: () => form,
    }),
  );
}

/** Deletes a voice made from a recording. */
export async function deleteClonedVoice(id: number): Promise<void> {
  await unwrapEmpty(client.DELETE('/admin/api/cloned-voices/{id}', { params: { path: { id } } }));
}

export type AccessKeyItem = Schemas['AccessKeyItem'];
export type AccessKeyList = Schemas['AccessKeyList'];
export type MadeKey = Schemas['MadeKey'];

/** The access keys of apps, and whether apps need a key. */
export const accessKeysQuery = queryOptions({
  queryKey: ['admin', 'access-keys'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/access-keys', { signal })),
  staleTime: 10_000,
});

/**
 * Makes a key for the app `name`. The answer is the only place the key is:
 * keep it in the dialog that shows it, never in a query or storage.
 */
export function makeAccessKey(name: string): Promise<MadeKey> {
  return unwrap(client.POST('/admin/api/access-keys', { body: { name } }));
}

/** Renames a key, turns it on or off, or says whether it may use pass-through. */
export function editAccessKey(
  id: number,
  change: { name?: string; on?: boolean; pass_through?: boolean },
): Promise<AccessKeyItem> {
  return unwrap(
    client.PATCH('/admin/api/access-keys/{id}', { params: { path: { id } }, body: change }),
  );
}

/** Deletes a key. */
export async function deleteAccessKey(id: number): Promise<void> {
  await unwrapEmpty(client.DELETE('/admin/api/access-keys/{id}', { params: { path: { id } } }));
}

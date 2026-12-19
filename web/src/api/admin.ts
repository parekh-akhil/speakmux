/**
 * The client of the admin API (`/admin/api/`), typed by the types generated
 * from its OpenAPI description (`admin.d.ts`, written by `npm run gen:api`).
 * Every request goes to the page's own origin with the session cookie, and
 * carries `X-Speakmux-Request: 1`, without which the gateway refuses a
 * change. A failure becomes a `GatewayError` with the gateway's code.
 */
import createClient from 'openapi-fetch';
import { queryOptions, useQuery } from '@tanstack/react-query';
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
  };
  const error = body.error ?? {};
  throw new GatewayError(
    found.response.status,
    typeof error.code === 'string' ? error.code : 'unknown',
    typeof error.message === 'string' ? error.message : found.response.statusText,
    typeof error.param === 'string' ? error.param : null,
  );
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

export const healthQuery = queryOptions({
  queryKey: ['admin', 'health'],
  queryFn: ({ signal }) => unwrap(client.GET('/admin/api/health', { signal })),
  refetchInterval: LIVE_MS,
  refetchIntervalInBackground: false,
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

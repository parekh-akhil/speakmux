/**
 * The access keys of the test gateway: made, listed, renamed, switched and
 * deleted as the admin API does, with the key itself only in the answer
 * that makes it.
 */
import { http, HttpResponse } from 'msw';

/** The key every key made in a test is, so that a test can look for it. */
export const MADE_SECRET = 'smx_0123456789abcdef0123456789abcdef0123456789abcdef0123456789zq42';

interface KeyShape {
  id: number;
  name: string;
  last_four: string;
  created_at: number;
  last_used_at: number | null;
  on: boolean;
  pass_through: boolean;
}

function initialAccess() {
  return {
    required: true,
    may_turn_off: true,
    file_keys: ['env:SPEAKMUX_GATEWAY_KEY'],
    keys: [
      {
        id: 1,
        name: 'Kitchen radio',
        last_four: 'ab12',
        created_at: 1_766_000_000,
        last_used_at: 1_766_160_000,
        on: true,
        pass_through: false,
      },
    ] as KeyShape[],
    next: 2,
  };
}

export let access = initialAccess();

export function resetAccess() {
  access = initialAccess();
}

function refused(status: number, code: string, message: string, param: string | null = null) {
  return HttpResponse.json(
    { error: { message, type: 'invalid_request_error', param, code } },
    { status },
  );
}

const listed = () =>
  HttpResponse.json({
    required: access.required,
    may_turn_off: access.may_turn_off,
    file_keys: access.file_keys,
    keys: access.keys,
  });

export const accessHandlers = [
  http.get('*/admin/api/access-keys', listed),
  http.post('*/admin/api/access-keys', async ({ request }) => {
    const { name } = (await request.json()) as { name: string };
    const trimmed = name.trim();
    if (access.keys.some((key) => key.name.toLowerCase() === trimmed.toLowerCase())) {
      return refused(409, 'name_taken', 'another access key has this name; choose another', 'name');
    }
    const key = {
      id: access.next++,
      name: trimmed,
      last_four: MADE_SECRET.slice(-4),
      created_at: 1_766_160_000,
      last_used_at: null,
      on: true,
      pass_through: false,
    };
    access.keys.push(key);
    return HttpResponse.json({ key, secret: MADE_SECRET }, { status: 201 });
  }),
  http.patch('*/admin/api/access-keys/:id', async ({ params, request }) => {
    const key = access.keys.find((found) => found.id === Number(params.id));
    if (!key) return refused(404, 'not_found', 'no access key has this number');
    const change = (await request.json()) as {
      name?: string;
      on?: boolean;
      pass_through?: boolean;
    };
    if (change.name !== undefined) key.name = change.name.trim();
    if (change.on !== undefined) key.on = change.on;
    if (change.pass_through !== undefined) key.pass_through = change.pass_through;
    return HttpResponse.json(key);
  }),
  http.delete('*/admin/api/access-keys/:id', ({ params }) => {
    const before = access.keys.length;
    access.keys = access.keys.filter((key) => key.id !== Number(params.id));
    if (access.keys.length === before) return refused(404, 'not_found', 'no access key');
    return new HttpResponse(null, { status: 204 });
  }),
];

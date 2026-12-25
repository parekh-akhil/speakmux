/** The outbound proxies on the Services page, against a fake gateway. */
import { act, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

type User = ReturnType<typeof userEvent.setup>;

const OFFICE = {
  name: 'office',
  url: 'http://proxy.example:3128',
  has_username: true,
  password: 'secret:OFFICE_PROXY_PASSWORD',
  password_in_clear: true,
};
const HOME = {
  name: 'home',
  url: 'socks5://127.0.0.1:1080',
  has_username: false,
  password: null,
  password_in_clear: false,
};

const panel = () => screen.findByRole('region', { name: 'Proxies' });

async function click(user: User, element: HTMLElement) {
  await act(() => user.click(element));
}

/** Picks `option` in the list called `label` within `where`. */
async function pick(user: User, where: HTMLElement, label: RegExp, option: RegExp) {
  await click(user, within(where).getByRole('button', { name: label }));
  await click(user, screen.getByRole('option', { name: option }));
}

describe('Proxies', () => {
  it('says how services are called when there is no proxy', async () => {
    renderAt('/services');
    expect(within(await panel()).getByText('directly')).toBeVisible();
    const card = await screen.findByRole('region', { name: 'Groq' });
    expect(within(card).queryByRole('button', { name: 'Choose a proxy' })).toBeNull();
  });

  it('names the variables of the environment that name a proxy', async () => {
    admin.proxies.environment = ['HTTPS_PROXY'];
    renderAt('/services');
    expect(
      within(await panel()).getByText('through the proxy that HTTPS_PROXY names'),
    ).toBeVisible();
  });

  it('adds a proxy with a password, then calls every service through it', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    await click(user, within(await panel()).getByRole('button', { name: 'Add a proxy' }));
    const dialog = await screen.findByRole('dialog', { name: 'Add a proxy' });
    const add = within(dialog).getByRole('button', { name: 'Add the proxy' });
    expect(add).toBeDisabled();
    await act(() => user.type(within(dialog).getByRole('textbox', { name: 'Name' }), OFFICE.name));
    await act(() =>
      user.type(within(dialog).getByRole('textbox', { name: 'Address' }), OFFICE.url),
    );
    await click(user, within(dialog).getByRole('radio', { name: 'User name and password' }));
    expect(add).toBeDisabled();
    await act(() =>
      user.type(within(dialog).getByRole('textbox', { name: 'User name' }), 'gateway'),
    );
    await act(() => user.type(within(dialog).getByLabelText('Password'), 'proxy-pass-0042'));
    await click(user, add);

    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved[0]).toEqual([
      {
        op: 'add_proxy',
        name: 'office',
        url: 'http://proxy.example:3128',
        username: 'gateway',
        password: { new_secret: { name: 'OFFICE_PROXY_PASSWORD', value: 'proxy-pass-0042' } },
      },
    ]);
    const shown = await panel();
    expect(await within(shown).findByText(OFFICE.url)).toBeVisible();
    expect(within(shown).getByText('Password sent unencrypted')).toBeVisible();

    await pick(user, shown, /Call every service/, /Through office/);
    await screen.findByText('Saved and in use');
    expect(admin.saved[1]).toEqual([{ op: 'network_proxy', proxy: 'office' }]);
  });

  it('refuses an address with a name or password in it, or a name that is taken', async () => {
    const user = userEvent.setup();
    admin.proxies.proxies = [OFFICE];
    renderAt('/services');
    await click(user, within(await panel()).getByRole('button', { name: 'Add a proxy' }));
    const dialog = await screen.findByRole('dialog', { name: 'Add a proxy' });
    await act(() => user.type(within(dialog).getByRole('textbox', { name: 'Name' }), 'office'));
    expect(within(dialog).getByText('Another proxy has this name.')).toBeVisible();
    await act(() =>
      user.type(within(dialog).getByRole('textbox', { name: 'Address' }), 'http://a:b@host:1'),
    );
    expect(within(dialog).getByText(/without a user name or password/)).toBeVisible();
    expect(within(dialog).getByRole('button', { name: 'Add the proxy' })).toBeDisabled();
  });

  it('changes only the address, and keeps the password it never shows', async () => {
    const user = userEvent.setup();
    admin.proxies.proxies = [{ ...OFFICE }];
    renderAt('/services');
    await click(user, within(await panel()).getByRole('button', { name: 'Change office' }));
    const dialog = await screen.findByRole('dialog', { name: 'Change office' });
    const address = within(dialog).getByRole('textbox', { name: 'Address' });
    await act(() => user.clear(address));
    await act(() => user.type(address, 'https://proxy.example:3129'));
    await click(user, within(dialog).getByRole('button', { name: 'Save' }));
    await screen.findByText('Saved and in use');
    expect(admin.saved).toEqual([
      [{ op: 'proxy_address', name: 'office', url: 'https://proxy.example:3129' }],
    ]);
  });

  it('drops the user name and password when it asks for nothing', async () => {
    const user = userEvent.setup();
    admin.proxies.proxies = [{ ...OFFICE }];
    renderAt('/services');
    await click(user, within(await panel()).getByRole('button', { name: 'Change office' }));
    const dialog = await screen.findByRole('dialog', { name: 'Change office' });
    await click(user, within(dialog).getByRole('radio', { name: 'Nothing' }));
    await click(user, within(dialog).getByRole('button', { name: 'Save' }));
    await screen.findByText('Saved and in use');
    expect(admin.saved).toEqual([
      [{ op: 'proxy_sign_in', name: 'office', username: null, password: null }],
    ]);
  });

  it('shows why a proxy in use cannot be removed', async () => {
    const user = userEvent.setup();
    admin.proxies.proxies = [HOME];
    const problem =
      'proxy `home` is used by provider `groq`; choose another proxy or none there first';
    gateway.use(
      http.post('*/admin/api/config/changes', () =>
        HttpResponse.json(
          {
            error: {
              message: problem,
              type: 'invalid_request_error',
              param: null,
              code: 'config_has_problems',
            },
            problems: [problem],
          },
          { status: 422 },
        ),
      ),
    );
    renderAt('/services');
    await click(user, within(await panel()).getByRole('button', { name: 'Remove home' }));
    const dialog = await screen.findByRole('dialog', { name: 'Remove home?' });
    await click(user, within(dialog).getByRole('button', { name: 'Remove' }));
    expect(await within(dialog).findByText(/used by provider/)).toBeVisible();
  });

  it('chooses a proxy for a service and another way for one key', async () => {
    const user = userEvent.setup();
    admin.proxies.proxies = [OFFICE, HOME];
    const groq = admin.services[0];
    groq?.keys.push({
      key: 'secret:GROQ_KEY_2',
      name: 'GROQ_KEY_2',
      source: 'secret',
      on: true,
      set: true,
      last_four: 'zq42',
      added_at: null,
      test: null,
    });
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });
    await click(user, await within(card).findByRole('button', { name: 'Choose a proxy' }));
    const dialog = await screen.findByRole('dialog', { name: 'How Groq is called' });
    await pick(user, dialog, /Call it/, /Through office/);
    await pick(user, dialog, /With the key GROQ_KEY_2/, /Directly/);
    await click(user, within(dialog).getByRole('button', { name: 'Save' }));
    await screen.findByText('Saved and in use');
    expect(admin.saved).toEqual([
      [
        { op: 'service_proxy', service: 'groq', proxy: 'office' },
        { op: 'key_proxy', service: 'groq', key: 'secret:GROQ_KEY_2', proxy: 'direct' },
      ],
    ]);
    const after = await screen.findByRole('region', { name: 'Groq' });
    expect(await within(after).findByText('through office')).toBeVisible();
    expect(within(after).getByText('directly')).toBeVisible();
  });

  it('tests the key of a new service through the proxy chosen for it', async () => {
    const user = userEvent.setup();
    admin.proxies.proxies = [HOME];
    const tested: unknown[] = [];
    gateway.use(
      http.post('*/admin/api/keys/test', async ({ request }) => {
        tested.push(await request.json());
        return HttpResponse.json({
          result: 'works',
          message: null,
          tested_at: 1_766_160_600,
          models: null,
        });
      }),
    );
    renderAt('/services');
    await panel();
    await click(user, await screen.findByRole('button', { name: 'Add a service' }));
    const dialog = await screen.findByRole('dialog', { name: 'Add a service' });
    await pick(user, dialog, /Which service/, /Deepgram/);
    await click(user, within(dialog).getByRole('button', { name: 'Next' }));
    await act(() => user.type(within(dialog).getByLabelText('Key'), 'dg-pasted-key-0042'));
    await pick(user, dialog, /Call it/, /Through home/);
    await click(user, within(dialog).getByRole('button', { name: 'Test the key' }));
    expect(await within(dialog).findByText('Works')).toBeVisible();
    expect(tested[0]).toMatchObject({ kind: 'deepgram', proxy: 'home' });
    await click(user, within(dialog).getByRole('button', { name: 'Next' }));
    await click(user, within(dialog).getByRole('button', { name: 'Add the service' }));
    await screen.findByText('Saved and in use');
    expect(admin.saved[0]?.[1]).toEqual({
      op: 'service_proxy',
      service: 'deepgram',
      proxy: 'home',
    });
  });

  it('shows the proxies as words when the page cannot change settings', async () => {
    admin.config = { ...admin.config, can_change: false };
    admin.proxies = { proxies: [HOME], network: 'home', environment: [] };
    renderAt('/services');
    const shown = await panel();
    expect(within(shown).getByText('through home')).toBeVisible();
    expect(within(shown).getByText('Asks for no user name')).toBeVisible();
    expect(within(shown).queryByRole('button')).toBeNull();
  });
});

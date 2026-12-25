import { act, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { access, MADE_SECRET } from '../../test/access';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
  window.localStorage.clear();
  window.sessionStorage.clear();
});
afterAll(() => gateway.close());

describe('Access keys', () => {
  it('makes a key, shows it once with Copy, and lists it by its last four characters', async () => {
    const user = userEvent.setup();
    renderAt('/access-keys');
    expect(await screen.findByRole('region', { name: 'Kitchen radio' })).toBeVisible();

    await act(() => user.click(screen.getByRole('button', { name: 'Make a key' })));
    const dialog = await screen.findByRole('dialog', { name: 'Make a key' });
    await act(() =>
      user.type(within(dialog).getByRole('textbox', { name: /Which app/ }), 'Website'),
    );
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Make the key' })));

    const shown = await screen.findByRole('dialog', { name: 'The key for Website' });
    expect(within(shown).getByText(MADE_SECRET)).toBeVisible();
    expect(within(shown).getByText(/shown only this once/)).toBeVisible();
    expect(within(shown).getByRole('button', { name: 'Copy the key' })).toBeVisible();
    await act(() => user.click(within(shown).getByRole('button', { name: 'Done' })));

    expect(screen.queryByText(MADE_SECRET)).toBeNull();
    const card = await screen.findByRole('region', { name: 'Website' });
    expect(within(card).getByText('smx_…zq42')).toBeVisible();
    expect(within(card).getByText(/never used/)).toBeVisible();
    expect(document.body.innerHTML).not.toContain(MADE_SECRET);
    expect(JSON.stringify({ ...window.localStorage })).not.toContain(MADE_SECRET);
    expect(JSON.stringify({ ...window.sessionStorage })).not.toContain(MADE_SECRET);
  });

  it('says when another key has the name, before it is sent', async () => {
    const user = userEvent.setup();
    renderAt('/access-keys');
    await screen.findByRole('region', { name: 'Kitchen radio' });

    await act(() => user.click(screen.getByRole('button', { name: 'Make a key' })));
    const dialog = await screen.findByRole('dialog', { name: 'Make a key' });
    await act(() =>
      user.type(within(dialog).getByRole('textbox', { name: /Which app/ }), 'kitchen RADIO'),
    );

    expect(within(dialog).getByText('Another key has this name.')).toBeVisible();
    expect(within(dialog).getByRole('button', { name: 'Make the key' })).toBeDisabled();
  });

  it('lets a key use pass-through once a service has it on', async () => {
    const user = userEvent.setup();
    const { unmount } = renderAt('/access-keys');
    await screen.findByRole('region', { name: 'Kitchen radio' });
    expect(screen.queryByRole('switch', { name: 'May use pass-through' })).toBeNull();
    unmount();

    const [service] = admin.services;
    Object.assign(service ?? {}, { passthrough: 'speech' });
    renderAt('/access-keys');
    const card = await screen.findByRole('region', { name: 'Kitchen radio' });
    const may = await within(card).findByRole('switch', { name: 'May use pass-through' });
    expect(may).not.toBeChecked();
    await act(() => user.click(may));
    expect(access.keys[0]).toMatchObject({ on: true, pass_through: true });
    expect(await within(card).findByRole('switch', { name: 'May use pass-through' })).toBeChecked();
  });

  it('turns a key off with Undo, renames it and deletes it after asking', async () => {
    const user = userEvent.setup();
    renderAt('/access-keys');
    const card = await screen.findByRole('region', { name: 'Kitchen radio' });

    await act(() => user.click(within(card).getByRole('switch', { name: 'On' })));
    expect(await screen.findByText(/Kitchen radio is off/)).toBeVisible();
    expect(access.keys[0]?.on).toBe(false);
    expect(await within(card).findByText('Off')).toBeVisible();
    await act(() => user.click(screen.getByRole('button', { name: 'Undo' })));
    expect(await within(card).findByRole('switch', { name: 'On' })).toBeChecked();
    expect(access.keys[0]?.on).toBe(true);

    await act(() => user.click(within(card).getByRole('button', { name: 'Rename' })));
    const rename = await screen.findByRole('dialog');
    const field = within(rename).getByRole('textbox', { name: 'Name' });
    await act(() => user.clear(field));
    await act(() => user.type(field, 'Hall speaker'));
    await act(() => user.click(within(rename).getByRole('button', { name: 'Save' })));
    const renamed = await screen.findByRole('region', { name: 'Hall speaker' });

    await act(() => user.click(within(renamed).getByRole('button', { name: 'Delete' })));
    const confirm = await screen.findByRole('dialog', { name: /Delete the key for Hall speaker/ });
    expect(within(confirm).getByText(/cannot be undone/)).toBeVisible();
    await act(() => user.click(within(confirm).getByRole('button', { name: 'Delete' })));

    expect(await screen.findByText('No keys yet')).toBeVisible();
    expect(access.keys).toEqual([]);
  });

  it('requires keys from the page while they are not required', async () => {
    const user = userEvent.setup();
    access.required = false;
    renderAt('/access-keys');
    const required = await screen.findByRole('switch', { name: 'Require a key from apps' });
    expect(required).not.toBeChecked();
    expect(screen.getByText(/any app on this computer can use the gateway/)).toBeVisible();

    await act(() => user.click(required));

    expect(admin.saved).toEqual([[{ op: 'require_keys', on: true }]]);
    expect(await screen.findByText(/A request without one is refused/)).toBeVisible();
  });

  it('says no app can use the gateway while keys are required and none is on', async () => {
    access.keys = [];
    access.file_keys = [];
    renderAt('/access-keys');

    expect(await screen.findByText('No app can use the gateway yet')).toBeVisible();
  });

  it('keeps the switch away while the gateway listens on a network address', async () => {
    access.may_turn_off = false;
    renderAt('/access-keys');

    expect(
      await screen.findByText(
        'The gateway listens on a network address, so keys are always required.',
      ),
    ).toBeVisible();
    expect(screen.queryByRole('switch', { name: 'Require a key from apps' })).toBeNull();
  });

  it('lists the keys of the settings file, which are changed there', async () => {
    renderAt('/access-keys');

    const file = await screen.findByRole('region', { name: 'Keys in the settings file' });
    expect(within(file).getByText('env:SPEAKMUX_GATEWAY_KEY')).toBeVisible();
  });
});

describe('Connect an app on Home', () => {
  it('shows the address and a snippet in each language with a route of each kind', async () => {
    const user = userEvent.setup();
    renderAt('/');
    const panel = await screen.findByRole('region', { name: 'Connect an app' });
    expect(within(panel).getByText(`${window.location.origin}/v1`)).toBeVisible();
    expect(within(panel).getByRole('link', { name: 'Make a key for an app' })).toHaveAttribute(
      'href',
      '/access-keys',
    );

    await act(() => user.click(within(panel).getByRole('button', { name: 'Show a code example' })));
    const code = () => panel.querySelector('pre')?.textContent ?? '';
    expect(code()).toContain('os.environ["SPEAKMUX_GATEWAY_KEY"]');
    expect(code()).toContain('model="everyday-listening"');
    await act(() => user.click(within(panel).getByRole('radio', { name: 'JavaScript' })));
    expect(code()).toContain('apiKey: process.env.SPEAKMUX_GATEWAY_KEY');
    await act(() => user.click(within(panel).getByRole('radio', { name: 'curl' })));
    expect(code()).toContain('-F model=everyday-listening');
  });
});

import { act, screen, within } from '@testing-library/react';
import { http, HttpResponse } from 'msw';
import userEvent, { type UserEvent } from '@testing-library/user-event';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { localModels, resetLocalModels } from '../../test/localModels';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
  resetLocalModels();
});
afterAll(() => gateway.close());

async function open(user: UserEvent) {
  renderAt('/routes');
  const button = await screen.findByRole('button', { name: 'Add a route' });
  await act(() => user.click(button));
  return screen.findByRole('dialog', { name: 'Add a route' });
}

/** Picks `option` in the list `label` of `dialog`. */
async function pick(user: UserEvent, dialog: HTMLElement, label: RegExp, option: RegExp) {
  await act(() => user.click(within(dialog).getByRole('button', { name: label })));
  await act(async () => user.click(await screen.findByRole('option', { name: option })));
}

describe('Add a route', () => {
  it('makes the first route from a service, with nothing to write by hand', async () => {
    admin.routes = [];
    const user = userEvent.setup();
    const dialog = await open(user);
    expect(screen.queryByText(/chains\.everyday-listening/)).toBeNull();
    expect(within(dialog).getByRole('textbox', { name: 'Name apps send' })).toHaveValue(
      'default-stt',
    );
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Add the route' })));

    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(await screen.findByRole('region', { name: 'default-stt' })).toBeVisible();
    expect(admin.saved).toEqual([
      [
        {
          op: 'add_route',
          name: 'default-stt',
          side: 'stt',
          targets: ['groq/whisper-large-v3-turbo'],
        },
      ],
    ]);
  });

  it('gives a speech route a second service and a voice on each', async () => {
    admin.services.push({
      ...admin.services[0]!,
      name: 'local',
      kind: 'local',
      display_name: 'This computer',
      keys: [],
      models: ['supertonic-3', 'another'].map((id) => ({
        ...admin.services[0]!.models[1]!,
        id,
      })),
    });
    localModels.list.models.push({
      ...localModels.list.models[1]!,
      name: 'another',
      state: 'absent',
    });
    const user = userEvent.setup();
    const dialog = await open(user);
    await pick(user, dialog, /What it does/, /Text to speech/);
    expect(within(dialog).getByRole('textbox', { name: 'Name apps send' })).toHaveValue(
      'default-tts',
    );
    await act(() => user.click(within(dialog).getByRole('button', { name: /When it fails, try/ })));
    // A model that is not downloaded answers nothing, so it is not offered.
    expect(
      await screen.findByRole('option', { name: 'This computer, supertonic-3' }),
    ).toBeVisible();
    expect(screen.queryByRole('option', { name: 'This computer, another' })).toBeNull();
    await act(() =>
      user.click(screen.getByRole('option', { name: 'This computer, supertonic-3' })),
    );
    expect(await within(dialog).findByRole('button', { name: /Voice on Groq/ })).toBeVisible();
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Add the route' })));

    expect(await screen.findByText('Saved and in use')).toBeVisible();
    const [changes] = admin.saved;
    expect(changes).toMatchObject([
      {
        op: 'add_route',
        name: 'default-tts',
        side: 'tts',
        targets: ['groq/canopylabs/orpheus-v1-english', 'local/supertonic-3'],
      },
      {
        op: 'add_alias',
        name: 'default',
        voices: [
          { target: 'groq/canopylabs/orpheus-v1-english' },
          { target: 'local/supertonic-3' },
        ],
      },
      { op: 'route_voice', route: 'default-tts', voice: 'default' },
    ]);
  });

  it('refuses a name that is taken or cannot be used', async () => {
    const user = userEvent.setup();
    const dialog = await open(user);
    const name = within(dialog).getByRole('textbox', { name: 'Name apps send' });
    await act(() => user.clear(name));
    await act(() => user.type(name, 'My route'));
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Add the route' })));
    expect(within(dialog).getByText('Use lowercase letters, digits, - and _.')).toBeVisible();
    await act(() => user.clear(name));
    await act(() => user.type(name, 'everyday-listening'));
    expect(within(dialog).getByText('There is a route of this name already.')).toBeVisible();
    expect(admin.saved).toEqual([]);
  });

  it('opens on what this computer can do, once it knows which models are here', async () => {
    admin.routes = [];
    const [stt, tts] = admin.services[0]!.models;
    admin.services = [
      {
        ...admin.services[0]!,
        name: 'local',
        kind: 'local',
        display_name: 'This computer',
        keys: [],
        models: [
          { ...stt!, id: 'whisper-turbo' },
          { ...tts!, id: 'supertonic-3' },
        ],
      },
    ];
    for (const model of localModels.list.models) {
      if (model.side === 'stt') model.state = 'absent';
    }
    // The list comes after the dialog is open.
    let send = () => {};
    const held = new Promise<void>((resolve) => (send = resolve));
    gateway.use(
      http.get('*/admin/api/local-models', async () => {
        await held;
        return HttpResponse.json(localModels.list);
      }),
    );
    const user = userEvent.setup();
    const dialog = await open(user);
    expect(within(dialog).getByRole('button', { name: 'Add the route' })).toBeDisabled();
    act(send);

    expect(await within(dialog).findByDisplayValue('default-tts')).toBeVisible();
    expect(within(dialog).getByRole('button', { name: /Try first/ })).toHaveTextContent(
      'This computer, supertonic-3',
    );
    expect(within(dialog).queryByText(/No service can do this yet/)).toBeNull();
  });

  it('says what to do when no service can serve a route', async () => {
    admin.routes = [];
    admin.services = [];
    const user = userEvent.setup();
    const dialog = await open(user);
    expect(within(dialog).getByText(/No service can do this yet/)).toBeVisible();
    expect(within(dialog).getByRole('button', { name: 'Add the route' })).toBeDisabled();
  });
});

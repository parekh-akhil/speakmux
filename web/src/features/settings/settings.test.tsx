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

describe('Services', () => {
  it('tests a key and says a service needs one key on', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });
    expect(within(card).getByText('…k9Qz')).toBeVisible();
    expect(within(card).getByText(/^Works/)).toBeVisible();
    expect(
      await within(card).findByText('A service needs one key on. Remove the service instead.'),
    ).toBeVisible();

    await act(() => user.click(within(card).getByRole('button', { name: 'Test' })));

    expect(await within(card).findAllByText(/^Works/)).toHaveLength(2);
  });

  it('says when a key may not read what the service billed', async () => {
    admin.services[0]!.keys[0]!.reads_billing = false;
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });

    expect(
      await within(card).findByText(/This key may not read what the service billed/),
    ).toBeVisible();
  });

  it('marks the models that send speech while they make it', async () => {
    const mark = 'Sends speech as it is made';
    admin.services[0]!.models.find((model) => model.side === 'tts')!.streams = true;
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });

    expect(within(card).getAllByText(mark)).toHaveLength(1);
    expect(within(card).getByText(mark).closest('li')).toHaveTextContent('orpheus');
  });

  it('adds a pasted key, shows it by its last characters, and undoes the save', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });
    await act(() => user.click(within(card).getByRole('button', { name: 'Add a key' })));
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByRole('textbox', { name: 'Name it' })).toHaveValue('GROQ_KEY');

    await act(() => user.type(within(dialog).getByLabelText('Key'), 'gsk-zq-pasted-key-zq42'));
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Test the key' })));
    expect(await within(dialog).findByText('Works')).toBeVisible();
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Add the key' })));

    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(admin.saved).toEqual([
      [
        {
          op: 'add_key',
          service: 'groq',
          key: { new_secret: { name: 'GROQ_KEY', value: 'gsk-zq-pasted-key-zq42' } },
        },
      ],
    ]);
    expect(await within(card).findByText('GROQ_KEY')).toBeVisible();
    expect(within(card).getByText('…zq42')).toBeVisible();
    expect(within(card).queryByText('gsk-zq-pasted-key-zq42')).toBeNull();

    await act(() => user.click(screen.getByRole('button', { name: 'Undo' })));
    expect(await screen.findByText('Back to the settings before')).toBeVisible();
  });

  it('turns a key off and on again', async () => {
    const user = userEvent.setup();
    admin.services[0]!.keys.push({
      key: 'secret:GROQ_KEY_2',
      name: 'GROQ_KEY_2',
      source: 'secret',
      on: true,
      set: true,
      last_four: 'ab12',
      added_at: 1_766_160_000,
      test: null,
    });
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });
    const off = await within(card).findAllByRole('button', { name: 'Turn off' });
    await act(() => user.click(off[1]!));

    expect(await within(card).findByText('Off')).toBeVisible();
    expect(admin.saved[0]).toEqual([
      { op: 'remove_key', service: 'groq', key: 'secret:GROQ_KEY_2' },
    ]);
    await act(() => user.click(within(card).getByRole('button', { name: 'Turn on' })));
    await screen.findByText('Saved and in use');
    expect(admin.saved[1]).toEqual([
      { op: 'add_key', service: 'groq', key: { secret: 'GROQ_KEY_2' } },
    ]);
  });

  it('adds a service of your own server in three steps', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    await screen.findByRole('region', { name: 'Groq' });
    await act(() => user.click(screen.getByRole('button', { name: 'Add a service' })));
    const dialog = await screen.findByRole('dialog', { name: 'Add a service' });
    expect(within(dialog).getByText('Step 1 of 3')).toBeVisible();
    const next = within(dialog).getByRole('button', { name: 'Next' });
    expect(next).toBeDisabled();

    await act(() => user.click(within(dialog).getByRole('button', { name: /Which service/ })));
    await act(() =>
      user.click(screen.getByRole('option', { name: /An OpenAI-compatible server/ })),
    );
    await act(() =>
      user.type(
        within(dialog).getByRole('textbox', { name: 'Address of the server' }),
        'http://127.0.0.1:9000/v1',
      ),
    );
    await act(() => user.click(next));
    expect(within(dialog).getByText('Step 2 of 3')).toBeVisible();
    await act(() =>
      user.click(within(dialog).getByRole('radio', { name: 'Environment variable' })),
    );
    await act(() => user.clear(within(dialog).getByRole('textbox', { name: 'Variable' })));
    await act(() =>
      user.type(within(dialog).getByRole('textbox', { name: 'Variable' }), 'LOCAL_KEY'),
    );
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Next' })));
    expect(within(dialog).getByText('Step 3 of 3')).toBeVisible();
    expect(within(dialog).getByRole('textbox', { name: 'Name in the settings file' })).toHaveValue(
      'openai_compatible',
    );
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Add the service' })));

    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved[0]).toEqual([
      {
        op: 'add_service',
        name: 'openai_compatible',
        kind: 'openai_compatible',
        base_url: 'http://127.0.0.1:9000/v1',
        display_name: 'An OpenAI-compatible server',
        key: { env: 'LOCAL_KEY' },
      },
    ]);
    expect(
      await screen.findByRole('region', { name: 'An OpenAI-compatible server' }),
    ).toBeVisible();
  });

  it('adds the models of this computer without asking for a key', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    await screen.findByRole('region', { name: 'Groq' });
    await act(() => user.click(screen.getByRole('button', { name: 'Add a service' })));
    const dialog = await screen.findByRole('dialog', { name: 'Add a service' });
    await act(() => user.click(within(dialog).getByRole('button', { name: /Which service/ })));
    await act(() => user.click(screen.getByRole('option', { name: /This computer/ })));
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Next' })));
    expect(within(dialog).getByText('Step 2 of 2')).toBeVisible();
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Back' })));
    expect(within(dialog).getByText('Step 1 of 2')).toBeVisible();
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Next' })));
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Add the service' })));

    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved[0]).toEqual([
      {
        op: 'add_service',
        name: 'local',
        kind: 'local',
        base_url: null,
        display_name: 'This computer',
        key: null,
      },
    ]);
    const card = await screen.findByRole('region', { name: 'This computer' });
    expect(within(card).getByText('It runs on this computer and needs no key.')).toBeVisible();
    expect(within(card).queryByRole('button', { name: 'Add a key' })).toBeNull();
    expect(within(card).queryByRole('button', { name: 'Pass-through' })).toBeNull();
  });

  it('adds Deepgram with a pasted key it tests first', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    await screen.findByRole('region', { name: 'Groq' });
    await act(() => user.click(screen.getByRole('button', { name: 'Add a service' })));
    const dialog = await screen.findByRole('dialog', { name: 'Add a service' });
    await act(() => user.click(within(dialog).getByRole('button', { name: /Which service/ })));
    expect(screen.getByRole('option', { name: /Gemini API/ })).toBeVisible();
    await act(() => user.click(screen.getByRole('option', { name: /Deepgram/ })));
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Next' })));

    await act(() => user.type(within(dialog).getByLabelText('Key'), 'dg-pasted-key-0042'));
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Test the key' })));
    expect(await within(dialog).findByText('Works')).toBeVisible();
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Next' })));
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Add the service' })));

    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved[0]).toEqual([
      {
        op: 'add_service',
        name: 'deepgram',
        kind: 'deepgram',
        base_url: null,
        display_name: 'Deepgram',
        key: { new_secret: { name: 'DEEPGRAM_KEY', value: 'dg-pasted-key-0042' } },
      },
    ]);
    expect(await screen.findByRole('region', { name: 'Deepgram' })).toBeVisible();
  });

  it('shows the problems a change would leave, and changes nothing', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });
    await act(() => user.click(within(card).getByRole('button', { name: 'Remove' })));
    const dialog = await screen.findByRole('dialog', { name: 'Remove Groq?' });
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Remove' })));

    expect(await screen.findByText('Nothing was changed')).toBeVisible();
    expect(screen.getByText(/names provider `groq`, which is not configured/)).toBeVisible();
    expect(admin.saved).toEqual([]);
  });

  it('says when the file was changed by hand, and reloads it', async () => {
    const user = userEvent.setup();
    gateway.use(
      http.post('*/admin/api/config/changes', () =>
        HttpResponse.json(
          {
            error: {
              message: 'changed',
              type: 'invalid_request_error',
              param: null,
              code: 'config_changed',
            },
            version: 'v7',
          },
          { status: 409 },
        ),
      ),
    );
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });
    await act(() => user.click(within(card).getByRole('button', { name: 'Rename' })));
    const dialog = await screen.findByRole('dialog');
    await act(() => user.type(within(dialog).getByRole('textbox'), ' fast'));
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Save' })));

    expect(await screen.findByText('Nothing was saved')).toBeVisible();
    await act(() => user.click(screen.getByRole('button', { name: 'Reload from file' })));
    expect(await screen.findByText('Reloaded from the file')).toBeVisible();
  });

  it('offers to reload a file changed by hand', async () => {
    admin.config = { ...admin.config, applied: false };
    renderAt('/services');
    expect(await screen.findByText('The settings file was changed by hand')).toBeVisible();
  });
});

describe('Routes', () => {
  it('keeps changes in a bar until they are saved', async () => {
    const user = userEvent.setup();
    renderAt('/routes');
    const card = await screen.findByRole('region', { name: 'Everyday listening' });
    const items = () =>
      within(card)
        .getAllByRole('listitem')
        .map((item) => item.textContent);
    expect(items().join('|')).toMatch(/whisper-large-v3-turbo.*whisper-large-v3[^-]/);

    const later = await within(card).findByRole('button', {
      name: 'Try groq/whisper-large-v3-turbo later',
    });
    await act(() => user.click(later));
    expect(await screen.findByText('1 change not saved yet')).toBeVisible();
    expect(items().join('|')).toMatch(/whisper-large-v3[^-].*whisper-large-v3-turbo/);

    const retry = within(card).getByRole('switch', { name: 'Tries a failed service again' });
    await act(() => user.click(retry));
    expect(screen.getByText('2 changes not saved yet')).toBeVisible();
    await act(() => user.click(retry));
    expect(screen.getByText('1 change not saved yet')).toBeVisible();

    await act(() => user.click(screen.getByRole('button', { name: 'Save' })));

    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(screen.queryByText(/not saved yet/)).toBeNull();
    expect(admin.saved).toEqual([
      [{ op: 'move_target', route: 'everyday-listening', step: 0, from: 0, to: 1 }],
    ]);
  });

  it('discards changes not saved', async () => {
    const user = userEvent.setup();
    renderAt('/routes');
    const card = await screen.findByRole('region', { name: 'Everyday listening' });
    await act(async () =>
      user.click(
        await within(card).findByRole('switch', { name: 'Moves on when a service fails' }),
      ),
    );
    await act(() => user.click(screen.getByRole('button', { name: 'Discard' })));
    expect(screen.queryByText(/not saved yet/)).toBeNull();
    expect(
      within(card).getByRole('switch', { name: 'Moves on when a service fails' }),
    ).toBeChecked();
    expect(admin.saved).toEqual([]);
  });

  it('shows the switches as words when the page cannot change settings', async () => {
    admin.config = { ...admin.config, can_change: false };
    renderAt('/routes');
    const card = await screen.findByRole('region', { name: 'Everyday listening' });
    expect(await within(card).findByText(/Tries a failed service again: on/)).toBeVisible();
    expect(within(card).queryByRole('switch')).toBeNull();
  });
});

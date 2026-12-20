import { act, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import type { Route, VoiceSettings } from '../../api/admin';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';
import { type PageChange, add, preview, previewVoices } from './edits';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

describe('Voices on Routes', () => {
  it('lists each voice name with its voice on each service, and says where it has none', async () => {
    renderAt('/routes');
    const voices = await screen.findByRole('region', { name: 'Voices' });
    const table = within(voices).getByRole('table');
    expect(within(table).getByRole('rowheader', { name: /Narrator/ })).toBeVisible();
    expect(within(table).getByText('troy')).toBeVisible();
    expect(within(table).getByText('Default of everyday-voice')).toBeVisible();
    expect(
      within(voices).getByText(
        /Narrator has no voice for Deepgram, aura-2, which everyday-voice uses/,
      ),
    ).toBeVisible();
  });

  it('adds a voice name and saves it with the other changes', async () => {
    const user = userEvent.setup();
    renderAt('/routes');
    const voices = await screen.findByRole('region', { name: 'Voices' });
    await act(() => user.click(within(voices).getByRole('button', { name: 'Add a voice' })));
    const dialog = await screen.findByRole('dialog', { name: 'Add a voice' });

    await act(() => user.click(within(dialog).getByRole('button', { name: 'Done' })));
    expect(within(dialog).getByText('Use lowercase letters, digits, - and _.')).toBeVisible();
    expect(within(dialog).getByText('Give it a voice on at least one service.')).toBeVisible();

    await act(() =>
      user.type(within(dialog).getByRole('textbox', { name: 'Name apps send' }), 'friendly'),
    );
    await act(() =>
      user.type(within(dialog).getByRole('textbox', { name: 'Name on this page' }), 'Friendly'),
    );
    await act(() =>
      user.type(
        within(dialog).getByRole('textbox', { name: 'Deepgram, aura-2' }),
        'aura-2-andromeda-en',
      ),
    );
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Done' })));

    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByText('1 change not saved yet')).toBeVisible();
    expect(within(voices).getByText('aura-2-andromeda-en')).toBeVisible();

    await act(() => user.click(screen.getByRole('button', { name: 'Save' })));
    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved).toEqual([
      [
        {
          op: 'add_alias',
          name: 'friendly',
          display_name: 'Friendly',
          voices: [{ target: 'deepgram/aura-2', voice: 'aura-2-andromeda-en' }],
        },
      ],
    ]);
  });

  it('changes a voice, renames the name and keeps the route default on it', async () => {
    const user = userEvent.setup();
    renderAt('/routes');
    const voices = await screen.findByRole('region', { name: 'Voices' });
    await act(async () =>
      user.click(await within(voices).findByRole('button', { name: 'Change Narrator' })),
    );
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByRole('button', { name: 'Remove' })).toBeDisabled();
    expect(within(dialog).getByText(/It is the default of everyday-voice/)).toBeVisible();

    const name = within(dialog).getByRole('textbox', { name: 'Name apps send' });
    await act(() => user.clear(name));
    await act(() => user.type(name, 'storyteller'));
    await act(() =>
      user.type(
        within(dialog).getByRole('textbox', { name: 'Deepgram, aura-2' }),
        'aura-2-orion-en',
      ),
    );
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Done' })));

    expect(screen.getByText('2 changes not saved yet')).toBeVisible();
    await act(() => user.click(screen.getByRole('button', { name: 'Save' })));
    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved).toEqual([
      [
        {
          op: 'alias_voice',
          alias: 'narrator',
          target: 'deepgram/aura-2',
          voice: 'aura-2-orion-en',
        },
        { op: 'rename_alias', from: 'narrator', to: 'storyteller' },
      ],
    ]);
    expect(admin.routes[1]!.default_voice).toBe('storyteller');
  });

  it('sets the default voice and language of a speech route', async () => {
    const user = userEvent.setup();
    renderAt('/routes');
    const card = await screen.findByRole('region', { name: 'everyday-voice' });
    expect(await within(card).findByText('Narrator')).toBeVisible();
    await act(() => user.click(within(card).getByRole('button', { name: 'Change defaults' })));
    const dialog = await screen.findByRole('dialog');
    const language = within(dialog).getByRole('textbox', { name: 'Language when none is found' });
    await act(() => user.clear(language));
    await act(() => user.type(language, 'hi'));
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Done' })));

    expect(screen.getByText('1 change not saved yet')).toBeVisible();
    await act(() => user.click(screen.getByRole('button', { name: 'Save' })));
    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved).toEqual([
      [{ op: 'route_language', route: 'everyday-voice', language: 'hi' }],
    ]);
  });

  it('switches the language settings and shows the rest as read from the file', async () => {
    const user = userEvent.setup();
    renderAt('/routes');
    const languages = await screen.findByRole('region', { name: 'Languages' });
    expect(within(languages).getByText('Hindi, from Devanagari letters')).toBeVisible();
    expect(within(languages).getByText('indian-voice')).toBeVisible();
    const enforce = within(languages).getByRole('switch', {
      name: 'Only use services that say they handle the language',
    });
    expect(enforce).not.toBeChecked();
    await act(() => user.click(enforce));
    await act(() => user.click(screen.getByRole('button', { name: 'Save' })));
    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved).toEqual([[{ op: 'language', switch: 'enforce', on: true }]]);
  });

  it('shows voices and languages as words when the page cannot change settings', async () => {
    admin.config = { ...admin.config, can_change: false };
    renderAt('/routes');
    const voices = await screen.findByRole('region', { name: 'Voices' });
    expect(within(voices).queryByRole('button', { name: 'Add a voice' })).toBeNull();
    const languages = screen.getByRole('region', { name: 'Languages' });
    expect(within(languages).queryByRole('switch')).toBeNull();
    expect(within(languages).getByText('Find the language from the text')).toBeVisible();
  });
});

describe('the changes of the Routes page', () => {
  const routes = [{ name: 'r', kind: 'tts', default_voice: 'a' }] as unknown as Route[];
  const voices: VoiceSettings = {
    enabled: true,
    aliases: [
      { name: 'a', display_name: null, voices: [{ target: 'x', voice: 'v', languages: {} }] },
    ],
    language: { detect: true, enforce: false, min_share_percent: 60, scripts: {} },
  };

  it('drops a setting that goes back to what was read', () => {
    const one = add(routes, voices, [], { op: 'language', switch: 'detect', on: false });
    expect(add(routes, voices, one, { op: 'language', switch: 'detect', on: true })).toEqual([]);
    const voice = add(routes, voices, [], {
      op: 'alias_voice',
      alias: 'a',
      target: 'x',
      voice: 'w',
    });
    expect(
      add(routes, voices, voice, { op: 'alias_voice', alias: 'a', target: 'x', voice: 'v' }),
    ).toEqual([]);
  });

  it('keeps a voice change made after a rename, and shows both', () => {
    const changes: PageChange[] = [
      { op: 'rename_alias', from: 'a', to: 'b' },
      { op: 'alias_voice', alias: 'b', target: 'x', voice: 'v' },
    ];
    const kept = changes.reduce((list, one) => add(routes, voices, list, one), [] as PageChange[]);
    expect(kept).toHaveLength(2);
    expect(previewVoices(voices, kept).aliases.map((alias) => alias.name)).toEqual(['b']);
    expect(
      preview(
        routes.map((route) => ({ ...route, steps: [] })),
        kept,
      )[0]!.default_voice,
    ).toBe('b');
  });
});

import { act, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

/** Gives the Groq key the models a test lists for it. */
function tested() {
  const key = admin.services[0]!.keys[0]!;
  key.models = {
    read_at: 1_766_160_600,
    per_key: true,
    models: [
      { id: 'whisper-large-v3-turbo', side: 'stt', voices: [] },
      { id: 'canopylabs/orpheus-v1-english', side: 'tts', voices: [] },
    ],
  };
}

describe('The models each key can use', () => {
  it('shows them after a test of the key', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });
    expect(
      within(card).getByText('Its list of models could not be read. Test it again to see them.'),
    ).toBeVisible();

    await act(async () => user.click(await within(card).findByRole('button', { name: 'Test' })));

    expect(await within(card).findByText('This key can use')).toBeVisible();
    expect(within(card).getAllByText('canopylabs/orpheus-v1-english').length).toBeGreaterThan(0);
  });

  it('chooses the models a service serves, marked by what its key can use', async () => {
    tested();
    const user = userEvent.setup();
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });
    await act(async () =>
      user.click(await within(card).findByRole('button', { name: 'Choose models' })),
    );
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByRole('switch', { name: 'whisper-large-v3-turbo' })).toBeChecked();
    expect(within(dialog).getByRole('switch', { name: 'whisper-large-v3' })).not.toBeChecked();
    expect(within(dialog).getByText('Not offered to its key')).toBeVisible();
    expect(within(dialog).getAllByText('Its key can use it')).toHaveLength(2);

    await act(() => user.click(within(dialog).getByRole('switch', { name: 'whisper-large-v3' })));
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Save' })));

    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved).toEqual([
      [{ op: 'service_models', service: 'groq', side: 'stt', models: null }],
    ]);
  });

  it('adds a service to a step and flags a model its key cannot use', async () => {
    tested();
    const user = userEvent.setup();
    renderAt('/routes');
    const card = await screen.findByRole('region', { name: 'Everyday listening' });
    const flags = await within(card).findAllByText("Its key can't use this model");
    expect(flags).toHaveLength(1);
    expect(flags[0]!.closest('li')?.textContent).toMatch(/whisper-large-v3$|whisper-large-v3[^-]/);

    await act(() =>
      user.click(within(card).getByRole('button', { name: 'Change groq/whisper-large-v3' })),
    );
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByText('Not offered to its key')).toBeVisible();
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Done' })));
    expect(screen.queryByText(/not saved yet/)).toBeNull();
  });

  it('adds a target from the models a service serves, its key’s first', async () => {
    tested();
    admin.services[0]!.models.push({
      id: 'whisper-large-v3',
      side: 'stt',
      formats: [],
      segments: true,
      words: true,
      clips: true,
      live: false,
      streams: false,
    });
    admin.routes[0]!.steps[0]!.targets = ['groq/whisper-large-v3'];
    const user = userEvent.setup();
    renderAt('/routes');
    const card = await screen.findByRole('region', { name: 'Everyday listening' });
    await act(async () =>
      user.click(await within(card).findByRole('button', { name: 'Add a service to step 1' })),
    );
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByText('Its key can use it')).toBeVisible();
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Done' })));

    expect(await screen.findByText('1 change not saved yet')).toBeVisible();
    await act(() => user.click(screen.getByRole('button', { name: 'Save' })));
    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved).toEqual([
      [
        {
          op: 'add_target',
          route: 'everyday-listening',
          step: 0,
          target: 'groq/whisper-large-v3-turbo',
        },
      ],
    ]);
  });

  it('says on Health check when a key was not offered a route’s model', async () => {
    admin.problems = {
      ...admin.problems,
      warnings: [
        {
          code: 'model_not_offered',
          route: 'everyday-listening',
          message:
            'the key `GROQ_API_KEY` of service `groq` was not offered model `whisper-large-v3` when it was last tested, so it may not be able to use it',
        },
      ],
    };
    renderAt('/health-check');
    expect(await screen.findByText(/last test did not list this model/)).toBeVisible();
    expect(screen.getByRole('link', { name: 'Change it on Routes' })).toHaveAttribute(
      'href',
      '/routes',
    );
  });
});

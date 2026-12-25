/** The models of this computer on the Services page, against a fake gateway. */
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { localModels, setLocalModel } from '../../test/localModels';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
beforeEach(() => {
  const [service] = admin.services;
  if (service) admin.services = [{ ...service, name: 'local', kind: 'local', keys: [] }];
});
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

type User = ReturnType<typeof userEvent.setup>;

async function click(user: User, element: HTMLElement) {
  await act(() => user.click(element));
}

const panel = () => screen.findByRole('region', { name: 'Models on this computer' });
const whisper = async () =>
  within(await panel()).findByRole('group', { name: 'Whisper large-v3-turbo by OpenAI' });
const supertonic = async () =>
  within(await panel()).findByRole('group', { name: 'Supertonic 3 by Supertone' });
const button = (inside: HTMLElement, name: string | RegExp) =>
  within(inside).getByRole('button', { name });

describe('Models on this computer', () => {
  it('shows none without the service for this computer', async () => {
    resetAdmin();
    renderAt('/services');
    await screen.findByRole('region', { name: 'Groq' });
    expect(screen.queryByRole('region', { name: 'Models on this computer' })).toBeNull();
  });

  it('says which are here, what the others take and how much room there is', async () => {
    renderAt('/services');
    expect(within(await whisper()).getByText('564 MB to download')).toBeVisible();
    expect(within(await supertonic()).getByText('Ready')).toBeVisible();
    expect(within(await supertonic()).getByText('1 GB on the disk')).toBeVisible();
    expect(within(await panel()).getByText(/42 GB free/)).toBeVisible();
  });

  it('downloads after a yes to the licence, shows how far it is, and stops', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    await click(user, button(await whisper(), /^Download/));
    const dialog = await screen.findByRole('dialog', {
      name: 'Download Whisper large-v3-turbo by OpenAI',
    });
    expect(within(dialog).getByText('Its licence: MIT')).toBeVisible();
    expect(within(dialog).getByText('You may use it for anything.')).toBeVisible();
    expect(within(dialog).getByRole('link', { name: 'Read the licence' })).toHaveAttribute(
      'href',
      'https://example.com/licence',
    );
    expect(within(dialog).getByText(/about 1.8 GB of memory/)).toBeVisible();
    expect(localModels.asked).toEqual([]);

    await click(user, button(dialog, 'Agree and download'));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(localModels.asked).toEqual(['download whisper-turbo MIT']);
    const row = await whisper();
    const bar = await within(row).findByRole('progressbar');
    expect(bar).toHaveAttribute('aria-valuenow', '25');
    expect(within(row).queryByRole('button', { name: /^Download/ })).toBeNull();

    // The page looks again by itself while a download is under way.
    act(() => setLocalModel('whisper-turbo', { state: 'unpacking' }));
    expect(await within(row).findByText('Unpacking', {}, { timeout: 5_000 })).toBeVisible();
    expect(within(row).getByRole('progressbar')).not.toHaveAttribute('aria-valuenow');

    await click(user, button(row, /^Stop/));
    expect(await within(row).findByRole('button', { name: /^Download/ })).toBeVisible();
    expect(localModels.asked).toContain('remove whisper-turbo');
  });

  it('goes on with a download that broke off, and says why it did', async () => {
    setLocalModel('whisper-turbo', {
      state: 'failed',
      received_bytes: 300_000_000,
      problem: 'the connection ended',
    });
    renderAt('/services');
    const row = await whisper();
    expect(within(row).getByRole('alert')).toHaveTextContent('the connection ended');
    expect(within(row).getByText('300 MB of 564 MB are here')).toBeVisible();
    expect(button(row, /^Go on with/)).toBeVisible();
    expect(button(row, /^Remove/)).toBeVisible();
  });

  it('offers a damaged model again', async () => {
    setLocalModel('supertonic-3', { state: 'broken' });
    renderAt('/services');
    const row = await supertonic();
    expect(within(row).getByText(/missing or was changed/)).toBeVisible();
    expect(button(row, /^Download/)).toBeVisible();
  });

  it('removes a model only after a question, and says when it cannot', async () => {
    const user = userEvent.setup();
    localModels.refusal = 'another program has the file open';
    renderAt('/services');
    await click(user, button(await supertonic(), /^Remove/));
    const dialog = await screen.findByRole('dialog', { name: 'Remove Supertonic 3 by Supertone?' });
    expect(localModels.asked).toEqual([]);
    await click(user, button(dialog, 'Remove'));
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('has the file open');

    localModels.refusal = null;
    await click(user, button(dialog, 'Remove'));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(await within(await supertonic()).findByText('564 MB to download')).toBeVisible();
  });

  it('says that a build without speech can use none', async () => {
    localModels.list = { ...localModels.list, built_in: false };
    renderAt('/services');
    expect(await within(await panel()).findByText(/built without speech/)).toBeVisible();
    expect(within(await panel()).queryByRole('button')).toBeNull();
  });
});

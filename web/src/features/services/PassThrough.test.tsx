/** Pass-through on the Services page, against a fake gateway. */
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

type User = ReturnType<typeof userEvent.setup>;

async function click(user: User, element: HTMLElement) {
  await act(() => user.click(element));
}

const groq = () => screen.findByRole('region', { name: 'Groq' });

async function open(user: User) {
  await click(user, within(await groq()).getByRole('button', { name: 'Pass-through' }));
  return screen.findByRole('dialog', { name: 'Pass-through to Groq' });
}

const choice = (dialog: HTMLElement, name: string) => within(dialog).getByRole('radio', { name });

describe('Pass-through', () => {
  it('is off until it is chosen, and the card then says what apps reach and where', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    expect(within(await groq()).queryByText('Pass-through:')).toBeNull();
    const dialog = await open(user);
    expect(choice(dialog, 'Nothing')).toBeChecked();
    await click(user, choice(dialog, 'Speech'));
    expect(within(dialog).getByText('/passthrough/groq/')).toBeVisible();
    expect(within(dialog).queryByText(/chat with its models/)).toBeNull();
    await click(user, within(dialog).getByRole('button', { name: 'Save' }));

    expect(await screen.findByText('Saved and in use')).toBeVisible();
    expect(admin.saved).toEqual([
      [{ op: 'service_passthrough', service: 'groq', passthrough: 'speech' }],
    ]);
    const card = await groq();
    expect(await within(card).findByText('Speech endpoints')).toBeVisible();
    expect(within(card).getByText('/passthrough/groq/')).toBeVisible();
  });

  it('warns before the whole account is opened', async () => {
    const user = userEvent.setup();
    renderAt('/services');
    const dialog = await open(user);
    await click(user, choice(dialog, 'Everything'));
    expect(within(dialog).getByText('This opens your whole account')).toBeVisible();
    await click(user, within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(admin.saved).toEqual([]);
  });

  it('says that speech and chat share an address with Gemini', async () => {
    const [service] = admin.services;
    Object.assign(service ?? {}, { kind: 'gemini', passthrough: 'speech' });
    const user = userEvent.setup();
    renderAt('/services');
    const dialog = await open(user);
    expect(within(dialog).getByText(/chat with its models/)).toBeVisible();
    // Nothing was changed, so nothing is saved.
    await click(user, within(dialog).getByRole('button', { name: 'Save' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(admin.saved).toEqual([]);
  });

  it('can be seen and not changed when the page cannot change settings', async () => {
    const [service] = admin.services;
    Object.assign(service ?? {}, { passthrough: 'all' });
    admin.config.can_change = false;
    renderAt('/services');
    const card = await groq();
    expect(await within(card).findByText('Every address, with your key')).toBeVisible();
    expect(within(card).queryByRole('button', { name: 'Pass-through' })).toBeNull();
  });
});

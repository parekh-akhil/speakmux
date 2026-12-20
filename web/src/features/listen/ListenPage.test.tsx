import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { gateway } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => gateway.resetHandlers());
afterAll(() => gateway.close());

describe('Listen', () => {
  it('asks for a recording before it sends anything', async () => {
    const user = userEvent.setup();
    renderAt('/listen');
    await screen.findByRole('heading', { level: 1, name: 'Listen' });
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Route or service/ })).toHaveTextContent(
        'everyday-listening',
      ),
    );

    await user.click(screen.getByRole('button', { name: 'Get the words' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('Add a recording first');
  });

  it('transcribes a chosen file and gives the language in words and the error rate', async () => {
    const user = userEvent.setup();
    renderAt('/listen');
    await screen.findByRole('heading', { level: 1, name: 'Listen' });

    const file = new File([new Uint8Array([1, 2, 3])], 'clip.mp3', { type: 'audio/mpeg' });
    const input = document.querySelector('input[type="file"]');
    expect(input).not.toBeNull();
    await user.upload(input as HTMLInputElement, file);
    await screen.findByText('clip.mp3');
    await user.click(screen.getByRole('button', { name: 'Check how accurate it was' }));
    await user.type(
      screen.getByLabelText('What was really said'),
      'What is the weather in Delhi today',
    );
    await user.click(screen.getByRole('button', { name: 'Get the words' }));

    const results = await screen.findByRole('region', { name: 'Results' });
    expect(
      await within(results).findByText('What is the weather in Mumbai today?'),
    ).toHaveAttribute('lang', 'en');
    expect(within(results).getByText(/Language: English\./)).toBeVisible();
    expect(within(results).getByText(/Word error rate 14%: 1 of 7 words differ/)).toBeVisible();
  });
});

import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import type { RecorderProblem } from '../../audio/microphone';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { FakeSocket } from '../../test/live';
import { renderAt } from '../../test/render';

/** The microphone of the tests: what it gives the page, and whether it is open. */
const microphone = vi.hoisted(() => ({
  hears: null as ((samples: Float32Array) => void) | null,
  problem: null as string | null,
}));
vi.mock('../../audio/microphone', () => ({
  canRecord: () => true,
  openMicrophone: (hears: (samples: Float32Array) => void) => {
    if (microphone.problem !== null) return Promise.reject(new Error(microphone.problem));
    microphone.hears = hears;
    return Promise.resolve({
      rate: 16_000,
      close: () => {
        microphone.hears = null;
        return Promise.resolve();
      },
    });
  },
}));

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
beforeEach(() => {
  FakeSocket.made = [];
  microphone.problem = null;
  vi.stubGlobal('WebSocket', FakeSocket);
  const [route] = admin.routes;
  if (route) route.live = true;
  const [model] = admin.services[0]?.models ?? [];
  if (model) model.live = true;
});
afterEach(() => {
  vi.unstubAllGlobals();
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

/** The page, ready to listen live. */
async function livePage() {
  const user = userEvent.setup();
  const page = renderAt('/listen');
  await user.click(await screen.findByRole('radio', { name: 'Live' }, { timeout: 5_000 }));
  const start = screen.getByRole('button', { name: 'Start listening' });
  await waitFor(() => expect(start).toBeEnabled());
  return { user, page, start };
}

/** The microphone hears `seconds` of speech. */
const speak = (seconds: number) =>
  act(() => microphone.hears?.(new Float32Array(16_000 * seconds)));

describe('Live on Listen', () => {
  it('shows words while they are said, then the text, the time and the cost', async () => {
    const { user, start } = await livePage();
    expect(screen.queryByRole('button', { name: 'Get the words' })).toBeNull();

    await user.click(start);
    const stop = await screen.findByRole('button', { name: 'Stop listening' });
    const socket = FakeSocket.made[0]!;
    act(() => socket.open());
    expect(socket.sent[0]?.session?.audio.input).toMatchObject({
      transcription: { model: 'everyday-listening' },
    });
    const results = screen.getByRole('region', { name: 'Results' });
    expect(within(results).getByText('Connecting to the service…')).toBeVisible();
    act(() => socket.updated());
    expect(within(results).getByText('Waiting for the first words…')).toBeVisible();

    speak(2);
    act(() => socket.partial('what is the'));
    expect(within(results).getByText('what is the')).toHaveAttribute('aria-hidden', 'true');
    act(() => {
      socket.delta('a', 'What is the weather?');
      socket.partial('and');
    });
    expect(within(results).getByText('What is the weather?')).toHaveAttribute(
      'aria-live',
      'polite',
    );
    expect(within(results).getByText(/First words after/)).toHaveTextContent('2 seconds of audio');
    expect(within(results).getByText(/About \$0\.02, at/)).toBeVisible();
    expect(within(results).getByText(/could not answer with live-1/)).toBeVisible();
    expect(within(results).queryByRole('button', { name: 'Copy text' })).toBeNull();

    await user.click(stop);
    expect(microphone.hears).toBeNull();
    expect(socket.sent.at(-1)?.type).toBe('input_audio_buffer.commit');
    act(() => {
      socket.committed('a');
      socket.completed('a', 'What is the weather?');
    });
    expect(await within(results).findByRole('button', { name: 'Copy text' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Start listening' })).toBeEnabled();
  });

  it('lets several services hear the same microphone, also when one of them fails', async () => {
    const { user, start } = await livePage();
    await user.click(screen.getByRole('switch', { name: 'Compare services side by side' }));
    await user.click(screen.getByRole('button', { name: 'Add another' }));
    await user.click(start);
    await screen.findByRole('button', { name: 'Stop listening' });
    const [first, second] = FakeSocket.made;
    act(() => {
      first!.open();
      second!.open();
      first!.updated();
      first!.says({ type: 'error', error: { code: 'provider_error', message: 'broke off' } });
      second!.updated();
    });

    speak(1);
    act(() => second!.delta('b', 'Hello.'));

    expect(first!.sent).toHaveLength(1);
    expect(second!.sent).toHaveLength(11);
    const [left, right] = within(screen.getByRole('region', { name: 'Results' })).getAllByRole(
      'article',
    );
    expect(left).toHaveTextContent('The gateway says it had a problem of its own.');
    expect(right).toHaveTextContent('Hello.');
    // The last one to end closes the microphone.
    act(() => second!.lose());
    expect(microphone.hears).toBeNull();
    expect(right).toHaveTextContent('Hello.');
    expect(right).toHaveTextContent('the service stopped part-way');
  });

  it('ends everything when the page is left', async () => {
    const { user, page, start } = await livePage();
    await user.click(start);
    await screen.findByRole('button', { name: 'Stop listening' });
    act(() => FakeSocket.made[0]!.open());

    page.unmount();

    expect(microphone.hears).toBeNull();
    expect(FakeSocket.made[0]!.readyState).toBe(FakeSocket.CLOSED);
  });

  it('says what to do when the browser refuses the microphone', async () => {
    microphone.problem = 'refused' satisfies RecorderProblem;
    const { user, start } = await livePage();
    await user.click(start);

    expect(await screen.findByText('The browser did not allow the microphone')).toBeVisible();
    expect(FakeSocket.made).toHaveLength(0);
    expect(screen.getByRole('button', { name: 'Start listening' })).toBeEnabled();
  });

  it('says so when no service hears live speech', async () => {
    resetAdmin();
    const user = userEvent.setup();
    renderAt('/listen');
    await user.click(await screen.findByRole('radio', { name: 'Live' }, { timeout: 5_000 }));

    expect(await screen.findByText('No service here hears live speech')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Start listening' })).toBeDisabled();
  });
});

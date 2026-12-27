import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { transcribe } from '../../api/gateway';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
  vi.restoreAllMocks();
});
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

  it('does not offer a model that only hears live speech', async () => {
    const listening = admin.services[0]?.models[0];
    expect(listening?.side).toBe('stt');
    if (listening) listening.clips = false;
    const user = userEvent.setup();
    renderAt('/listen');

    const choice = await screen.findByRole('button', { name: /Route or service/ });
    await waitFor(() => expect(choice).toHaveTextContent('everyday-listening'));
    await user.click(choice);

    const names = (await screen.findAllByRole('option')).map((option) => option.textContent);
    expect(names).toHaveLength(1);
    expect(names[0]).toContain('everyday-listening');
  });

  it('asks a model with no segments for word timings, or with a prompt for the text alone', async () => {
    // The form as the page gives it to `fetch`: newer versions of Node cannot
    // read a form with a file back from a request in these tests.
    const sent: FormData[] = [];
    vi.spyOn(globalThis, 'fetch').mockImplementation((_, init) => {
      sent.push(init?.body as FormData);
      return Promise.resolve(
        Response.json({ text: 'hello', words: [{ word: 'hello', start: 0, end: 1 }] }),
      );
    });
    const file = new Blob([new Uint8Array([1])]);
    const base = { model: 'gemini-listening', file, fileName: 'a.wav', segments: false };

    const plain = await transcribe(base);
    await transcribe({ ...base, prompt: 'Mumbai' });
    await transcribe({ ...base, prompt: 'Mumbai', words: true });
    await transcribe({ ...base, segments: true });

    const asked = sent.map((form) => [
      form.get('response_format'),
      form.getAll('timestamp_granularities[]').map(String).join(','),
    ]);
    expect(asked).toEqual([
      ['verbose_json', 'word'],
      ['json', ''],
      ['verbose_json', 'word'],
      ['verbose_json', ''],
    ]);
    expect(plain.words).toEqual([]);
  });
});

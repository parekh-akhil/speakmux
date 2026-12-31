import { act, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { encodeWav } from '../../audio/wav';
import { clonedVoices } from '../../test/clonedVoices';
import { gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

/** A WAV file of `seconds` seconds. */
function recording(seconds: number): File {
  const samples = new Float32Array(8_000 * seconds);
  return new File([encodeWav(samples, 8_000)], 'asha.wav', { type: 'audio/wav' });
}

/** Opens the form and picks `file`. */
async function withRecording(user: ReturnType<typeof userEvent.setup>, file: File) {
  renderAt('/voices');
  await act(async () => user.click(await screen.findByRole('button', { name: 'Clone a voice' })));
  const input = document.querySelector<HTMLInputElement>('input[type="file"]');
  if (!input) throw new Error('no file input');
  await act(() => user.upload(input, file));
  await screen.findByText('asha.wav');
}

const AGREED = 'The person in the recording agreed to have their voice cloned';

describe('Cloned voices', () => {
  it('makes a voice only once the speaker agreed, and deletes it after asking', async () => {
    const user = userEvent.setup();
    await withRecording(user, recording(6));
    await act(() => user.type(screen.getByRole('textbox', { name: /Name of the voice/ }), 'Asha'));
    const make = screen.getByRole('button', { name: 'Make the voice' });
    expect(make).toBeDisabled();
    expect(clonedVoices.asked).toEqual([]);

    await act(() => user.click(screen.getByRole('switch', { name: AGREED })));
    await act(() => user.click(make));

    expect(await screen.findByText('Asha is ready')).toBeVisible();
    expect(clonedVoices.asked).toHaveLength(1);
    const [asked] = clonedVoices.asked;
    expect(asked).toMatchObject({ name: 'Asha', service: 'gnani', speaker_agreed: 'true' });
    expect(asked).toHaveProperty('file');
    const card = await screen.findByRole('region', { name: 'Asha' });
    expect(within(card).getByText('gnani/vachana-vc-v1')).toBeVisible();

    await act(() => user.click(within(card).getByRole('button', { name: 'Delete' })));
    const dialog = await screen.findByRole('dialog', { name: 'Delete the voice Asha?' });
    await act(() => user.click(within(dialog).getByRole('button', { name: 'Delete' })));
    expect(await screen.findByText('No cloned voices yet')).toBeVisible();
    expect(clonedVoices.voices).toEqual([]);
  });

  it('says when a recording is too short, and what the service says is wrong', async () => {
    const user = userEvent.setup();
    await withRecording(user, recording(2));
    expect(screen.getByText('This recording has the wrong length')).toBeVisible();
    await act(() => user.type(screen.getByRole('textbox', { name: /Name of the voice/ }), 'Asha'));
    await act(() => user.click(screen.getByRole('switch', { name: AGREED })));
    expect(screen.getByRole('button', { name: 'Make the voice' })).toBeDisabled();

    await act(() => user.click(screen.getByRole('button', { name: 'Use a different recording' })));
    const input = document.querySelector<HTMLInputElement>('input[type="file"]');
    clonedVoices.refusal = 'gnani: This key may not clone.';
    await act(() => user.upload(input as HTMLInputElement, recording(6)));
    await act(async () =>
      user.click(await screen.findByRole('button', { name: 'Make the voice' })),
    );
    expect(await screen.findByText('gnani: This key may not clone.')).toBeVisible();
    expect(screen.getByText('asha.wav')).toBeVisible();
  });

  it('says which service to add when none can clone', async () => {
    clonedVoices.able = false;
    renderAt('/voices');
    expect(await screen.findByText('None of your services can clone a voice')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Clone a voice' })).toBeNull();
  });
});

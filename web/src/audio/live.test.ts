import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeAudioContext } from '../test/audio';
import { canPlayLive, startLiveSound } from './live';
import { encodeWav } from './wav';

beforeEach(() => {
  FakeAudioContext.made = [];
  vi.stubGlobal('AudioContext', FakeAudioContext);
});
afterEach(() => vi.unstubAllGlobals());

/** A WAV file of `samples` at 24000 Hz, as bytes. */
function wav(samples: number[]): Uint8Array {
  return new Uint8Array(encodeWav(new Float32Array(samples), 24_000));
}

describe('a sound that plays while it arrives', () => {
  it('plays each part right after the one before it', () => {
    const sound = startLiveSound();
    const [context] = FakeAudioContext.made;
    const file = wav(Array.from({ length: 4_800 }, () => 0.5));

    sound.push(file.subarray(0, 44 + 4_800));
    sound.push(file.subarray(44 + 4_800));

    const [first, second] = context!.sources;
    expect(first?.buffer?.data).toHaveLength(2_400);
    expect(first?.buffer?.data[0]).toBeCloseTo(0.5, 3);
    expect(first?.startedAt).toBeCloseTo(0.15);
    expect(second?.startedAt).toBeCloseTo(0.25);
  });

  it('keeps a header or a sample that is cut between two parts', () => {
    const sound = startLiveSound();
    const file = wav([0.25, -0.5, 0.75]);

    sound.push(file.subarray(0, 30));
    sound.push(file.subarray(30, 47));
    sound.push(file.subarray(47));

    const heard = FakeAudioContext.made[0]!.sources.flatMap((source) => [
      ...(source.buffer?.data ?? []),
    ]);
    expect(heard).toHaveLength(3);
    expect(heard[1]).toBeCloseTo(-0.5, 3);
    expect(heard[2]).toBeCloseTo(0.75, 3);
  });

  it('goes on after a pause when a part comes late', () => {
    const sound = startLiveSound();
    const [context] = FakeAudioContext.made;
    sound.push(wav([0.1, 0.1]));
    context!.currentTime = 3;

    sound.push(new Uint8Array(4));

    expect(context!.sources[1]?.startedAt).toBeCloseTo(3.15);
  });

  it('is finished when its last part has been heard', async () => {
    const sound = startLiveSound();
    const [context] = FakeAudioContext.made;
    sound.push(wav([0.1, 0.1]));
    const end = sound.finish();
    await vi.waitFor(() => expect(context!.sources[0]?.onended).not.toBeNull());
    expect(context!.state).toBe('running');

    context!.sources[0]?.onended?.();

    await end;
    expect(context!.state).toBe('closed');
  });

  it('is finished at once when it is stopped, held back, over or silent', async () => {
    const stopped = startLiveSound();
    stopped.push(wav([0.1]));
    const end = stopped.finish();
    stopped.stop();
    await end;
    stopped.push(new Uint8Array(4));
    expect(FakeAudioContext.made[0]!.sources).toHaveLength(1);

    const held = startLiveSound();
    FakeAudioContext.made[1]!.state = 'suspended';
    held.push(wav([0.1]));
    await held.finish();

    const heard = startLiveSound();
    heard.push(wav([0.1]));
    FakeAudioContext.made[2]!.currentTime = 5;
    await heard.finish();

    const unreadable = startLiveSound();
    unreadable.push(new Uint8Array(60));
    await unreadable.finish();
    expect(FakeAudioContext.made[3]!.sources).toHaveLength(0);
  });

  it('needs a browser with Web Audio', () => {
    expect(canPlayLive()).toBe(true);
    vi.unstubAllGlobals();
    expect(canPlayLive()).toBe(false);
  });
});

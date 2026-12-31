import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeAudioContext } from '../test/audio';
import { startVoice } from './voice';

beforeEach(() => {
  FakeAudioContext.made = [];
  vi.stubGlobal('AudioContext', FakeAudioContext);
});
afterEach(() => vi.unstubAllGlobals());

/** `seconds` of silence as the gateway sends it. */
const sound = (seconds: number) => new Uint8Array(24_000 * 2 * seconds);

describe('the voice of an agent', () => {
  it('plays the parts one after another and says when all have been heard', () => {
    const quiet = vi.fn();
    const voice = startVoice(quiet);
    const context = FakeAudioContext.made[0]!;

    voice.push('a', sound(1));
    voice.push('a', sound(0.5));

    expect(context.sources.map((source) => source.startedAt)).toEqual([0.1, 1.1]);
    context.sources[0]?.onended?.();
    expect(quiet).not.toHaveBeenCalled();
    context.sources[1]?.onended?.();
    expect(quiet).toHaveBeenCalledOnce();
    expect(voice.hush()).toBeNull();
  });

  it('falls silent and tells how much of the answer was heard', () => {
    const voice = startVoice(() => undefined);
    const context = FakeAudioContext.made[0]!;
    voice.push('a', sound(1));
    voice.push('a', sound(1));
    voice.push('a', sound(1));
    context.sources[0]?.onended?.();
    context.currentTime = 1.35;

    expect(voice.hush()).toEqual({ item: 'a', ms: 1_250 });

    expect(context.sources.map((source) => source.isStopped)).toEqual([false, true, true]);
    // What still comes of that answer is not played; the next one is.
    voice.push('a', sound(1));
    expect(context.sources).toHaveLength(3);
    voice.push('b', sound(1));
    expect(context.sources[3]?.startedAt).toBeCloseTo(1.45);
  });

  it('plays nothing once it is stopped', () => {
    const voice = startVoice(() => undefined);
    voice.push('a', sound(1));
    voice.stop();
    voice.stop();
    voice.push('b', sound(1));

    const context = FakeAudioContext.made[0]!;
    expect(context.state).toBe('closed');
    expect(context.sources).toHaveLength(1);
  });
});

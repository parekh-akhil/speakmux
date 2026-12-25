import { describe, expect, it } from 'vitest';
import { PIECE_RATE, pieces } from './pieces';

/** A second of a tone of `hertz`, at `rate`, in the blocks of an audio worklet. */
function heard(hertz: number, rate: number): Int16Array[] {
  const given: Int16Array[] = [];
  const cut = pieces(rate, (piece) => given.push(piece));
  const samples = Float32Array.from(
    { length: rate },
    (_, index) => 0.5 * Math.sin((2 * Math.PI * hertz * index) / rate),
  );
  for (let at = 0; at < rate; at += 128) cut.push(samples.subarray(at, at + 128));
  cut.end();
  return given;
}

/** How loud the middle of `given` is, as the amplitude of a tone. */
function loudness(given: Int16Array[]): number {
  const all = given.flatMap((piece) => [...piece]).slice(1_600, 14_400);
  const mean = all.reduce((sum, sample) => sum + (sample / 0x8000) ** 2, 0) / all.length;
  return Math.sqrt(2 * mean);
}

describe('pieces of what the microphone hears', () => {
  it.each([48_000, 44_100, 16_000, 8_000])('are 100 ms long at 16 kHz, from %i Hz', (rate) => {
    const given = heard(440, rate);
    expect(given[0]).toHaveLength(PIECE_RATE / 10);
    const total = given.reduce((sum, piece) => sum + piece.length, 0);
    expect(total).toBeGreaterThan(15_900);
    expect(total).toBeLessThan(16_300);
    expect(loudness(given)).toBeCloseTo(0.5, 1);
  });

  it('keep the shape of a tone and drop one that is too high for them', () => {
    const all = heard(440, 44_100).flatMap((piece) => [...piece]);
    let crossings = 0;
    for (let index = 1_601; index < 14_401; index += 1) {
      if ((all[index - 1] ?? 0) < 0 && (all[index] ?? 0) >= 0) crossings += 1;
    }
    expect(crossings / 0.8).toBeCloseTo(440, -1);
    expect(loudness(heard(11_000, 48_000))).toBeLessThan(0.005);
  });

  it('do not turn over when a sample is louder than there is room for', () => {
    const given: Int16Array[] = [];
    const cut = pieces(PIECE_RATE, (piece) => given.push(piece));
    cut.push(new Float32Array([2, -2]));
    cut.end();
    expect([...(given[0] ?? [])].slice(0, 2)).toEqual([0x7fff, -0x8000]);
  });
});

import { describe, expect, it } from 'vitest';
import { encodeWav, wavDuration } from './wav';

describe('encodeWav', () => {
  it('writes a 16 kHz mono WAV whose length reads back', () => {
    const samples = new Float32Array(16_000).fill(0.5);
    const wav = encodeWav(samples, 16_000);
    expect(wav.byteLength).toBe(44 + 32_000);
    expect(wavDuration(wav)).toBeCloseTo(1, 5);
  });

  it('clamps samples outside -1 to 1', () => {
    const wav = encodeWav(new Float32Array([2, -2]), 8000);
    const view = new DataView(wav);
    expect(view.getInt16(44, true)).toBe(0x7fff);
    expect(view.getInt16(46, true)).toBe(-0x8000);
  });
});

describe('wavDuration', () => {
  it('measures a streamed WAV whose size fields are placeholders', () => {
    const wav = encodeWav(new Float32Array(24_000), 24_000);
    const view = new DataView(wav);
    view.setUint32(4, 0xffffffff, true);
    view.setUint32(40, 0xffffffff, true);
    expect(wavDuration(wav)).toBeCloseTo(1, 5);
  });

  it('gives null for bytes that are not WAV', () => {
    expect(wavDuration(new TextEncoder().encode('ID3 not a wav file').buffer)).toBeNull();
  });
});

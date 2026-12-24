import { describe, expect, it } from 'vitest';
import { encodeWav, wavDuration, wavFormat, wholeWav } from './wav';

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

describe('wavFormat', () => {
  it('finds the samples, and asks for more until they start', () => {
    const wav = new Uint8Array(encodeWav(new Float32Array(10), 24_000));
    expect(wavFormat(wav.subarray(0, 4))).toBe('more');
    expect(wavFormat(wav.subarray(0, 43))).toBe('more');
    expect(wavFormat(wav.subarray(0, 44))).toEqual({
      channels: 1,
      sampleRate: 24_000,
      bits: 16,
      frameBytes: 2,
      dataStart: 44,
    });
    expect(wavFormat(new TextEncoder().encode('ID3 not a wav file'))).toBeNull();
  });
});

describe('wholeWav', () => {
  it('joins the parts and writes the real lengths', async () => {
    const wav = new Uint8Array(encodeWav(new Float32Array(100).fill(0.5), 24_000));
    const streamed = wav.slice();
    streamed.fill(0xff, 4, 8);
    streamed.fill(0xff, 40, 44);
    const whole = wholeWav([streamed.subarray(0, 20), streamed.subarray(20)]);
    expect(whole.type).toBe('audio/wav');
    expect(new Uint8Array(await whole.arrayBuffer())).toEqual(wav);
  });
});

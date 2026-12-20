import { describe, expect, it } from 'vitest';
import { parseAttempts, parseRouting } from './routing';

describe('parseAttempts', () => {
  it('reads targets, outcomes and counts', () => {
    expect(
      parseAttempts('first/whisper-large-v3 provider_auth, groq/whisper-large-v3 ok').attempts,
    ).toEqual([
      { target: 'first/whisper-large-v3', outcome: 'provider_auth', count: 1 },
      { target: 'groq/whisper-large-v3', outcome: 'ok', count: 1 },
    ]);
    expect(parseAttempts('groq/whisper-large-v3 provider_error x2').attempts).toEqual([
      { target: 'groq/whisper-large-v3', outcome: 'provider_error', count: 2 },
    ]);
  });

  it('keeps a hidden model and reads the count of attempts left out', () => {
    const { attempts, more } = parseAttempts('groq/(model not shown) ok, +3 more');
    expect(attempts).toEqual([{ target: 'groq/(model not shown)', outcome: 'ok', count: 1 }]);
    expect(more).toBe(3);
  });

  it('gives nothing for an empty or missing header', () => {
    expect(parseAttempts('')).toEqual({ attempts: [], more: 0 });
    expect(parseAttempts(null)).toEqual({ attempts: [], more: 0 });
  });
});

describe('parseRouting', () => {
  it('reads every routing header', () => {
    const headers = new Headers({
      'x-speakmux-provider': 'groq',
      'x-speakmux-model': 'whisper-large-v3',
      'x-speakmux-latency-ms': '840',
      'x-speakmux-attempts': 'groq/whisper-large-v3 ok',
      'x-speakmux-ignored': 'instructions, language',
    });
    expect(parseRouting(headers)).toEqual({
      provider: 'groq',
      model: 'whisper-large-v3',
      latencyMs: 840,
      attempts: [{ target: 'groq/whisper-large-v3', outcome: 'ok', count: 1 }],
      more: 0,
      ignored: ['instructions', 'language'],
      cost: null,
      language: null,
    });
  });

  it('reads the estimated cost of a playground answer', () => {
    const headers = new Headers({
      'x-speakmux-cost-usd': '0.00079200',
      'x-speakmux-price-as-of': '2026-12-11',
    });
    expect(parseRouting(headers).cost).toEqual({ usd: 0.000792, asOf: '2026-12-11' });
  });

  it('leaves out a cost it cannot read', () => {
    for (const [usd, asOf] of [
      ['-1', '2026-12-11'],
      ['free', '2026-12-11'],
      ['0.1', 'yesterday'],
    ] as const) {
      const headers = new Headers({
        'x-speakmux-cost-usd': usd,
        'x-speakmux-price-as-of': asOf,
      });
      expect(parseRouting(headers).cost).toBeNull();
    }
    expect(parseRouting(new Headers()).cost).toBeNull();
  });
});

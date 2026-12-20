import { describe, expect, it } from 'vitest';
import { wordErrorRate, words } from './wer';

describe('words', () => {
  it('ignores case, punctuation and the danda', () => {
    expect(words(' What is the weather in Mumbai today? ')).toEqual([
      'what',
      'is',
      'the',
      'weather',
      'in',
      'mumbai',
      'today',
    ]);
    expect(words('आज मुंबई में मौसम कैसा है।')).toEqual(['आज', 'मुंबई', 'में', 'मौसम', 'कैसा', 'है']);
  });
});

describe('wordErrorRate', () => {
  it('is zero for the same words', () => {
    expect(wordErrorRate('What is the weather?', 'what is the weather')).toEqual({
      errors: 0,
      total: 4,
      rate: 0,
    });
  });

  it('counts a substitution, a deletion and an insertion once each', () => {
    expect(wordErrorRate('a b c d', 'a x c').errors).toBe(2);
    expect(wordErrorRate('a b', 'a b c').errors).toBe(1);
  });

  it('has no rate without reference words', () => {
    expect(wordErrorRate('', 'anything').rate).toBeNull();
  });
});

import { describe, expect, it } from 'vitest';
import { languageOfText } from './script';

describe('languageOfText', () => {
  it('names the script most letters are in', () => {
    expect(languageOfText('Your order has shipped.')).toBe('en');
    expect(languageOfText('नमस्ते, आपका स्वागत है।')).toBe('hi');
    expect(languageOfText('આજે સુરતમાં હવામાન કેવું છે?')).toBe('gu');
    expect(languageOfText('ठीक है, मैं आपका workout playlist चला रहा हूँ।')).toBe('hi');
  });

  it('gives null without letters', () => {
    expect(languageOfText('123 ?!')).toBeNull();
  });
});

describe('formatters', () => {
  it('names languages and short times in words', async () => {
    const { languageName, took } = await import('./format');
    expect(languageName('english')).toBe('English');
    expect(languageName('hi')).toBe('Hindi');
    expect(languageName('gu')).toBe('Gujarati');
    expect(took(840)).toBe('840 milliseconds');
    expect(took(1250)).toBe('1.25 seconds');
  });
});

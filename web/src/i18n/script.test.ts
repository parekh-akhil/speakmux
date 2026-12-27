import { describe, expect, it } from 'vitest';
import { languageOfText } from './script';

describe('languageOfText', () => {
  it('names the language that a script gives away', () => {
    expect(languageOfText('今日は晴れです')).toBe('ja');
    expect(languageOfText('今天天气很好')).toBe('zh');
    expect(languageOfText('Добро пожаловать')).toBe('ru');
    expect(languageOfText('नमस्ते, आपका स्वागत है।')).toBe('hi');
    expect(languageOfText('આજે સુરતમાં હવામાન કેવું છે?')).toBe('gu');
    expect(languageOfText('ठीक है, मैं आपका workout playlist चला रहा हूँ।')).toBe('hi');
  });

  it('gives null for Latin letters and without letters', () => {
    expect(languageOfText('Your order has shipped.')).toBeNull();
    expect(languageOfText('123 ?!')).toBeNull();
  });
});

describe('languageOptions', () => {
  it('lists the languages of the browser first, then all others by name', async () => {
    const { LANGUAGES } = await import('./languages');
    const { languageOptions } = await import('../features/shared/languageOptions');
    const options = languageOptions('Yours', 'All');
    expect(options[0]).toEqual({ id: 'en', label: 'English', group: 'Yours' });
    expect(options.map((option) => option.id).sort()).toEqual([...LANGUAGES].sort());
    const others = options.filter((option) => option.group === 'All');
    expect(others[0]?.label).toBe('Afrikaans');
    // Every code has a name, so none is shown as a code.
    expect(options.filter((option) => option.label === option.id)).toEqual([]);
  });
});

describe('formatters', () => {
  it('names languages and short times in words', async () => {
    const { languageName, took } = await import('./format');
    expect(languageName('english')).toBe('English');
    expect(languageName('Portuguese')).toBe('Portuguese');
    expect(languageName('ja')).toBe('Japanese');
    expect(languageName('hi')).toBe('Hindi');
    expect(languageName('gu')).toBe('Gujarati');
    expect(took(840)).toBe('840 milliseconds');
    expect(took(1250)).toBe('1.25 seconds');
  });
});

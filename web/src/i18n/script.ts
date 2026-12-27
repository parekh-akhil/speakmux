/**
 * Which script a text is written in, so the page can mark it with its
 * language, for screen readers and fonts. The gateway finds the language to
 * speak it in by itself (`[language.scripts]`).
 */

/** Scripts that stand for one language, most of all; Latin says nothing. */
const SCRIPTS: [RegExp, string][] = Object.entries({
  Arabic: 'ar',
  Armenian: 'hy',
  Bengali: 'bn',
  Cyrillic: 'ru',
  Devanagari: 'hi',
  Ethiopic: 'am',
  Georgian: 'ka',
  Greek: 'el',
  Gujarati: 'gu',
  Gurmukhi: 'pa',
  Hangul: 'ko',
  Hebrew: 'he',
  Hiragana: 'ja',
  Kannada: 'kn',
  Katakana: 'ja',
  Khmer: 'km',
  Lao: 'lo',
  Malayalam: 'ml',
  Myanmar: 'my',
  Oriya: 'or',
  Sinhala: 'si',
  Tamil: 'ta',
  Telugu: 'te',
  Thai: 'th',
  // After the two of Japanese, which writes with Han too.
  Han: 'zh',
}).map(([script, code]) => [new RegExp(`\\p{Script=${script}}`, 'u'), code]);

/** The language that the letters of `text` give away, or null. */
export function languageOfText(text: string): string | null {
  return SCRIPTS.find(([script]) => script.test(text))?.[1] ?? null;
}

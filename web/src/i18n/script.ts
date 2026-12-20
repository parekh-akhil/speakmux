/**
 * Which script a text is written in, so the page can mark it with its
 * language (for screen readers and fonts) and suggest the language to send.
 */

const DEVANAGARI = /\p{Script=Devanagari}/gu;
const GUJARATI = /\p{Script=Gujarati}/gu;
const LATIN = /\p{Script=Latin}/gu;

/** `hi` or `gu` when most letters are Devanagari or Gujarati, `en` for Latin, else null. */
export function languageOfText(text: string): 'en' | 'hi' | 'gu' | null {
  const devanagari = text.match(DEVANAGARI)?.length ?? 0;
  const gujarati = text.match(GUJARATI)?.length ?? 0;
  const latin = text.match(LATIN)?.length ?? 0;
  const most = Math.max(devanagari, gujarati, latin);
  if (most === 0) return null;
  if (most === devanagari) return 'hi';
  if (most === gujarati) return 'gu';
  return 'en';
}

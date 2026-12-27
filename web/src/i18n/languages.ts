/**
 * The languages Speak and Listen offer, and the code of a language that a
 * service names in words. A service may know fewer or more: the gateway
 * passes a code on, and a model that lists its languages refuses another.
 */

/** Codes of ISO 639-1, of the languages the speech models of the day list. */
export const LANGUAGES = (
  'af am ar as az ba be bg bn bo br bs ca cs cy da de el en es et eu fa fi fo fr ga gl gu ha he ' +
  'hi hr ht hu hy id ig is it ja jv ka kk km kn ko ky lb ln lo lt lv mg mi mk ml mn mr ms mt my ' +
  'ne nl nn no oc om or pa pl ps pt ro ru rw sa sd si sk sl sn so sq sr su sv sw ta te tg th ti ' +
  'tk tl tr tt ug uk ur uz vi wo xh yi yo zh zu'
).split(' ');

let codes: Map<string, string> | null = null;

/** The code of a language that is given as its English name, as Groq does, or as a code. */
export function codeOf(language: string): string {
  const lower = language.toLowerCase();
  if (codes === null) {
    const names = new Intl.DisplayNames(['en'], { type: 'language' });
    codes = new Map(LANGUAGES.map((code) => [(names.of(code) ?? code).toLowerCase(), code]));
  }
  return codes.get(lower) ?? lower;
}

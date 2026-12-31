/**
 * Friendly names for what the configuration calls by short codes. Display
 * names from the configuration come with a later stage; until then the page
 * names the services it knows and shows any other name as written.
 */

import { codeOf } from '../i18n/languages';

/** The services the page has a colour and a name for. */
export type KnownService = 'groq' | 'gemini' | 'deepgram' | 'gnani' | 'openai' | 'sarvam';

const KNOWN: Record<KnownService, string> = {
  groq: 'Groq',
  gemini: 'Gemini',
  deepgram: 'Deepgram',
  gnani: 'Gnani',
  openai: 'OpenAI',
  sarvam: 'Sarvam',
};

/**
 * The kind of any server that speaks OpenAI's format, and an entry named
 * after it: not OpenAI's own service, though the name starts with it.
 */
const OPENAI_FORMAT = /^openai[-_]compatible/;

/** The service a provider entry or a `provider/model` belongs to, when known. */
export function serviceOf(name: string): KnownService | null {
  const entry = (name.split('/')[0] ?? '').toLowerCase();
  if (OPENAI_FORMAT.test(entry)) return null;
  for (const service of Object.keys(KNOWN) as KnownService[]) {
    if (entry === service || entry.startsWith(`${service}-`) || entry.startsWith(`${service}_`)) {
      return service;
    }
  }
  return null;
}

/** The name to show for a provider entry. */
export function serviceName(entry: string): string {
  const known = serviceOf(entry);
  if (known !== null && entry.toLowerCase() === known) {
    return KNOWN[known];
  }
  return entry;
}

/** The provider entry and model of a `provider/model`. */
export function splitTarget(target: string): { entry: string; model: string } {
  const slash = target.indexOf('/');
  if (slash < 0) {
    return { entry: target, model: '' };
  }
  return { entry: target.slice(0, slash), model: target.slice(slash + 1) };
}

/** The code of a language, without its region, from a code or an English name. */
export function languageCode(language: string | null): string | null {
  if (language === null) return null;
  return codeOf(language).split('-')[0] ?? null;
}

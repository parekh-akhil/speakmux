/**
 * The language of the page. English is loaded with the page; another
 * catalogue is loaded when it is asked for.
 */
import { i18n } from '@lingui/core';
import { messages as english } from './locales/en/messages.po';

/** The languages the page can be shown in. */
export type Locale = 'en' | 'pseudo';

i18n.load('en', english);
i18n.activate('en');

/** Shows the page in `locale`, loading its catalogue first. */
export async function activateLocale(locale: Locale): Promise<void> {
  if (locale === 'en') {
    i18n.activate('en');
  } else {
    const { messages } = await import('./locales/pseudo/messages.po');
    i18n.loadAndActivate({ locale, messages });
  }
  document.documentElement.lang = locale === 'pseudo' ? 'en' : locale;
}

/** Where the page keeps the language it is shown in: a preference, not a secret. */
export const LANGUAGE_KEY = 'speakmux.language';

/**
 * The language this browser asked for, or English. Only English and the
 * made-up `pseudo` language exist for now; `pseudo` shows which text is not
 * translated and which does not fit, and the tests use it.
 */
export function storedLocale(): Locale {
  try {
    return window.localStorage.getItem(LANGUAGE_KEY) === 'pseudo' ? 'pseudo' : 'en';
  } catch {
    return 'en';
  }
}

export { i18n };

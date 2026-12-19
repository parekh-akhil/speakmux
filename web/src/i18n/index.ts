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

export { i18n };

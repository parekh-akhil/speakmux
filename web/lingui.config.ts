import { defineConfig } from '@lingui/cli';

/**
 * Lingui: every string of the page is written in English in the code and
 * extracted into a catalogue per language. `pseudo` is a made-up language
 * with longer, accented text, used by the tests to find text that is not
 * translated or does not fit.
 */
export default defineConfig({
  sourceLocale: 'en',
  locales: ['en', 'pseudo'],
  pseudoLocale: 'pseudo',
  fallbackLocales: { default: 'en' },
  catalogs: [
    {
      path: '<rootDir>/src/i18n/locales/{locale}/messages',
      include: ['<rootDir>/src'],
      exclude: ['**/node_modules/**', '**/*.test.*', '**/*.stories.*'],
    },
  ],
});

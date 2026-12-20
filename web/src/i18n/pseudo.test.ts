import { msg } from '@lingui/core/macro';
import { describe, expect, it } from 'vitest';
import { activateLocale, i18n, LANGUAGE_KEY, storedLocale } from './index';

describe('The pseudo language', () => {
  it('is chosen in this browser only by its stored name', () => {
    window.localStorage.removeItem(LANGUAGE_KEY);
    expect(storedLocale()).toBe('en');
    window.localStorage.setItem(LANGUAGE_KEY, 'pseudo');
    expect(storedLocale()).toBe('pseudo');
    window.localStorage.setItem(LANGUAGE_KEY, 'fr');
    expect(storedLocale()).toBe('en');
    window.localStorage.removeItem(LANGUAGE_KEY);
  });

  it('changes every letter of a text, so text left in English stands out', async () => {
    await activateLocale('pseudo');
    const shown = i18n._(msg`Home`);
    await activateLocale('en');

    expect(shown).not.toBe('Home');
    expect(shown.normalize('NFD').replace(/\p{M}/gu, '')).toContain('Home');
  });
});

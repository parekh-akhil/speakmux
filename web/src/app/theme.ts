/**
 * The theme: Light, Dark or Auto (follows the device). It is saved in
 * localStorage, a preference and not a secret, and applied as data-theme on
 * the root element. public/theme-init.js applies the saved one before the
 * first paint and must read the same key.
 */
import { useCallback, useSyncExternalStore } from 'react';

export type Theme = 'light' | 'dark' | 'auto';

export const THEME_KEY = 'speakmux.theme';

const listeners = new Set<() => void>();

function isTheme(value: unknown): value is Theme {
  return value === 'light' || value === 'dark' || value === 'auto';
}

/** The theme on the page now. */
export function currentTheme(): Theme {
  const value = document.documentElement.dataset.theme;
  return isTheme(value) ? value : 'auto';
}

/** Applies `theme` and saves it for the next visit. */
export function setTheme(theme: Theme): void {
  document.documentElement.dataset.theme = theme;
  try {
    window.localStorage.setItem(THEME_KEY, theme);
  } catch {
    // Storage can be blocked; the theme still applies to this visit.
  }
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** The theme and the way to change it. */
export function useTheme(): [Theme, (theme: Theme) => void] {
  const theme = useSyncExternalStore(subscribe, currentTheme, (): Theme => 'auto');
  const change = useCallback((next: Theme) => setTheme(next), []);
  return [theme, change];
}

/**
 * Whether the sidebar is collapsed to a rail of icons on a desktop. It is
 * saved in localStorage, a preference and not a secret, and applied as
 * data-sidebar on the root element. public/theme-init.js applies the saved
 * one before the first paint and must read the same key.
 */
import { useCallback, useSyncExternalStore } from 'react';

const SIDEBAR_KEY = 'speakmux.sidebar';

const listeners = new Set<() => void>();

/** Whether the sidebar is collapsed now. */
function isCollapsed(): boolean {
  return document.documentElement.dataset.sidebar === 'collapsed';
}

/** Collapses or widens the sidebar and saves it for the next visit. */
function setCollapsed(collapsed: boolean): void {
  if (collapsed) {
    document.documentElement.dataset.sidebar = 'collapsed';
  } else {
    delete document.documentElement.dataset.sidebar;
  }
  try {
    if (collapsed) {
      window.localStorage.setItem(SIDEBAR_KEY, 'collapsed');
    } else {
      window.localStorage.removeItem(SIDEBAR_KEY);
    }
  } catch {
    // Storage can be blocked; the choice still applies to this visit.
  }
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Whether the sidebar is collapsed, and the way to change it. */
export function useSidebarCollapsed(): [boolean, (collapsed: boolean) => void] {
  const collapsed = useSyncExternalStore(subscribe, isCollapsed, () => false);
  const change = useCallback((next: boolean) => setCollapsed(next), []);
  return [collapsed, change];
}

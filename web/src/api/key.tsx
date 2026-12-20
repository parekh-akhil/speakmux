/**
 * The gateway key of this tab. It lives in React state only: never in
 * storage, a cookie or the URL, so it is gone when the tab closes or reloads.
 * Without authentication (a gateway on this computer with
 * `[server.auth] enabled = false`) no key is needed and none is asked for.
 */
import { createContext, useContext, useMemo, useState, type ReactNode } from 'react';

interface KeyState {
  /** The key to send, or null to send none. */
  key: string | null;
  /** Sets or forgets the key. */
  setKey: (key: string | null) => void;
}

const KeyContext = createContext<KeyState>({ key: null, setKey: () => undefined });

/** Holds the gateway key for the page below it. */
export function GatewayKeyProvider({ children }: { children: ReactNode }) {
  const [key, setKey] = useState<string | null>(null);
  const value = useMemo(() => ({ key, setKey }), [key]);
  return <KeyContext value={value}>{children}</KeyContext>;
}

/** The gateway key of this tab and the way to change it. */
export function useGatewayKey(): KeyState {
  return useContext(KeyContext);
}

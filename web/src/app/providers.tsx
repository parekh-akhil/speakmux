/** Everything the pages share: server data, toasts, language. */
import type { ReactNode } from 'react';
import { I18nProvider } from '@lingui/react';
import { QueryCache, QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { GatewayError, isSignedOut } from '../api/gateway';
import { i18n } from '../i18n';
import { ToastProvider } from '../ui/Toast';

/**
 * A new query client. A request the gateway refused is not retried. When a
 * request finds the session ended, the session is read again, and the page
 * moves to Sign in (see `useSessionGuard`).
 */
export function makeQueryClient(): QueryClient {
  const client: QueryClient = new QueryClient({
    queryCache: new QueryCache({
      onError: (error) => {
        if (isSignedOut(error)) void client.invalidateQueries({ queryKey: ['session'] });
      },
    }),
    defaultOptions: {
      queries: {
        retry: (failures, error) =>
          failures < 2 &&
          !(error instanceof GatewayError && error.status >= 400 && error.status < 500),
        refetchOnWindowFocus: true,
      },
      mutations: { retry: false },
    },
  });
  return client;
}

export function Providers({ client, children }: { client: QueryClient; children: ReactNode }) {
  return (
    <I18nProvider i18n={i18n}>
      <QueryClientProvider client={client}>
        <ToastProvider>{children}</ToastProvider>
      </QueryClientProvider>
    </I18nProvider>
  );
}

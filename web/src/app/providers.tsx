/** Everything the pages share: server data, the gateway key, toasts, language. */
import type { ReactNode } from 'react';
import { I18nProvider } from '@lingui/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { GatewayKeyProvider } from '../api/key';
import { GatewayError } from '../api/gateway';
import { i18n } from '../i18n';
import { ToastProvider } from '../ui/Toast';

/** A new query client. A request the gateway refused is not retried. */
export function makeQueryClient(): QueryClient {
  return new QueryClient({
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
}

export function Providers({ client, children }: { client: QueryClient; children: ReactNode }) {
  return (
    <I18nProvider i18n={i18n}>
      <QueryClientProvider client={client}>
        <GatewayKeyProvider>
          <ToastProvider>{children}</ToastProvider>
        </GatewayKeyProvider>
      </QueryClientProvider>
    </I18nProvider>
  );
}

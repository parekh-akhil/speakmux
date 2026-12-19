import type { QueryClient } from '@tanstack/react-query';
import { createRouter, type RouterHistory } from '@tanstack/react-router';
import { routeTree } from '../routeTree.gen';
import { RouteError } from './RouteError';

/** What every route can reach while it loads. */
export interface RouterContext {
  queryClient: QueryClient;
}

/** The router of the page, reading server data through `queryClient`. */
export function makeRouter(queryClient: QueryClient, history?: RouterHistory) {
  return createRouter({
    routeTree,
    context: { queryClient },
    history,
    defaultErrorComponent: RouteError,
    defaultPreload: 'intent',
    // Data comes from TanStack Query, which keeps it fresh itself.
    defaultPreloadStaleTime: 0,
    scrollRestoration: true,
  });
}

declare module '@tanstack/react-router' {
  interface Register {
    router: ReturnType<typeof makeRouter>;
  }
}

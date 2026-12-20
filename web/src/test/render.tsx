/** Renders a page of the app at a path, with everything the app provides. */
import { render } from '@testing-library/react';
import { createMemoryHistory, createRouter, RouterProvider } from '@tanstack/react-router';
import { makeQueryClient, Providers } from '../app/providers';
import { RouteError } from '../app/RouteError';
import { routeTree } from '../routeTree.gen';

export function renderAt(path: string) {
  const router = createRouter({
    routeTree,
    history: createMemoryHistory({ initialEntries: [path] }),
    defaultErrorComponent: RouteError,
  });
  const client = makeQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  return render(
    <Providers client={client}>
      <RouterProvider router={router} />
    </Providers>,
  );
}

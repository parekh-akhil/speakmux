/** Renders a page of the app at a path, with everything the app provides. */
import { render } from '@testing-library/react';
import { createMemoryHistory, RouterProvider } from '@tanstack/react-router';
import { makeQueryClient, Providers } from '../app/providers';
import { makeRouter } from '../app/router';

export function renderAt(path: string) {
  const client = makeQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  const router = makeRouter(client, createMemoryHistory({ initialEntries: [path] }));
  return {
    router,
    ...render(
      <Providers client={client}>
        <RouterProvider router={router} />
      </Providers>,
    ),
  };
}

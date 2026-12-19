import { createRootRoute, Outlet } from '@tanstack/react-router';
import { NotFound } from '../app/RouteError';
import { Shell } from '../app/Shell';

export const Route = createRootRoute({
  component: () => (
    <Shell>
      <Outlet />
    </Shell>
  ),
  notFoundComponent: NotFound,
});

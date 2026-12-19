import { createFileRoute } from '@tanstack/react-router';
import { routesQuery } from '../api/admin';
import { RoutesPage } from '../features/routes/RoutesPage';

export const Route = createFileRoute('/routes')({
  loader: ({ context }) => void context.queryClient.prefetchQuery(routesQuery),
  component: RoutesPage,
});

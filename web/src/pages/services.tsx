import { createFileRoute } from '@tanstack/react-router';
import { servicesQuery } from '../api/admin';
import { ServicesPage } from '../features/services/ServicesPage';

export const Route = createFileRoute('/services')({
  loader: ({ context }) => void context.queryClient.prefetchQuery(servicesQuery),
  component: ServicesPage,
});

import { createFileRoute } from '@tanstack/react-router';
import { proxiesQuery, servicesQuery } from '../api/admin';
import { ServicesPage } from '../features/services/ServicesPage';

export const Route = createFileRoute('/services')({
  loader: ({ context }) => {
    void context.queryClient.prefetchQuery(servicesQuery);
    void context.queryClient.prefetchQuery(proxiesQuery);
  },
  component: ServicesPage,
});

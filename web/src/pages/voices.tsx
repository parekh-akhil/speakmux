import { createFileRoute } from '@tanstack/react-router';
import { clonedVoicesQuery } from '../api/admin';
import { VoicesPage } from '../features/voices/VoicesPage';

export const Route = createFileRoute('/voices')({
  loader: ({ context }) => void context.queryClient.prefetchQuery(clonedVoicesQuery),
  component: VoicesPage,
});

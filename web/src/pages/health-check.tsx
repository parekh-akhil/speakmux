import { createFileRoute } from '@tanstack/react-router';
import { healthQuery, problemsQuery } from '../api/admin';
import { HealthPage } from '../features/health/HealthPage';

export const Route = createFileRoute('/health-check')({
  loader: ({ context }) => {
    void context.queryClient.prefetchQuery(problemsQuery);
    void context.queryClient.prefetchQuery(healthQuery);
  },
  component: HealthPage,
});

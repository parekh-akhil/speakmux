import { createFileRoute } from '@tanstack/react-router';
import { accessKeysQuery } from '../api/admin';
import { AccessKeysPage } from '../features/access-keys/AccessKeysPage';

export const Route = createFileRoute('/access-keys')({
  loader: ({ context }) => void context.queryClient.prefetchQuery(accessKeysQuery),
  component: AccessKeysPage,
});

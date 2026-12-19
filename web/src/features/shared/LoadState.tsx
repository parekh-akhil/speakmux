/**
 * What a view of server data shows while it loads and when it fails:
 * skeletons the size of what they stand for, and an error with Try again.
 */
import type { ReactNode } from 'react';
import { Trans } from '@lingui/react/macro';
import type { UseQueryResult } from '@tanstack/react-query';
import { Button } from '../../ui/Button';
import { Notice } from '../../ui/Notice';
import { Skeleton } from '../../ui/Skeleton';

export function LoadState<T>({
  query,
  rows = 3,
  children,
}: {
  query: UseQueryResult<T>;
  rows?: number;
  children: (data: T) => ReactNode;
}) {
  if (query.data !== undefined) return <>{children(query.data)}</>;
  if (query.isError) {
    return (
      <Notice
        tone="bad"
        title={<Trans>This could not be loaded</Trans>}
        action={
          <Button variant="secondary" onPress={() => void query.refetch()}>
            <Trans>Try again</Trans>
          </Button>
        }
      >
        <Trans>The gateway did not answer as expected. Check that it is running.</Trans>
      </Notice>
    );
  }
  return (
    <div aria-busy="true" className="grid gap-4">
      {Array.from({ length: rows }, (_, index) => (
        <Skeleton key={index} className="h-28 w-full rounded-panel" />
      ))}
    </div>
  );
}

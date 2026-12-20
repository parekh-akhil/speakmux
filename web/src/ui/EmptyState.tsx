/**
 * What an empty view says: what it means, and the one next step.
 */
import type { ReactNode } from 'react';

export function EmptyState({
  icon,
  title,
  children,
  action,
}: {
  icon?: ReactNode;
  title: ReactNode;
  children?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center gap-3 rounded-panel border-[1.5px] border-dashed border-dash px-6 py-10 text-center">
      {icon ? (
        <span aria-hidden="true" className="text-muted">
          {icon}
        </span>
      ) : null}
      <p className="font-heading text-lg font-bold">{title}</p>
      {children ? <div className="max-w-prose text-text-2">{children}</div> : null}
      {action}
    </div>
  );
}

/** A raised panel: the card every section of a page sits on. */
import type { HTMLAttributes } from 'react';
import { cn } from './cn';

export function Panel({ className, ...props }: HTMLAttributes<HTMLElement>) {
  return (
    <section
      {...props}
      className={cn(
        'rounded-panel bg-panel p-5 shadow-panel tablet:p-6.5 flex flex-col gap-4',
        className,
      )}
    />
  );
}

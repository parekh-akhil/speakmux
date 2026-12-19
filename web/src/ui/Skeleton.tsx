/**
 * The shape of what is coming, shown while it loads, sized like the real
 * thing so nothing moves when it arrives. The region around it carries
 * aria-busy and a name; the shapes themselves are hidden from screen readers.
 */
import { cn } from './cn';

export function Skeleton({ className }: { className?: string }) {
  return <span aria-hidden="true" className={cn('sm-skeleton block rounded-[10px]', className)} />;
}

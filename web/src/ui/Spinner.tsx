/**
 * A spinning ring for a wait. It is decoration: the words next to it, in a
 * live region, say what is happening.
 */
import { cn } from './cn';

export function Spinner({ className }: { className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        'sm-spin inline-block size-5 shrink-0 rounded-full border-[3px] border-current border-r-transparent',
        className,
      )}
    />
  );
}

/** Three dots that pulse, for a short wait inside text. */
export function Dots() {
  return (
    <span aria-hidden="true" className="sm-dots inline-flex items-center gap-1">
      <span className="size-2 rounded-full bg-current" />
      <span className="size-2 rounded-full bg-current" />
      <span className="size-2 rounded-full bg-current" />
    </span>
  );
}

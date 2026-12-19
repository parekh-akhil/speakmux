/**
 * The letter badge of a service, in that service's colour, so a list of
 * results reads like a row of familiar faces. The name is always written
 * next to it; the badge itself is decoration.
 */
import { serviceOf } from '../api/names';
import { cn } from './cn';

export function ServiceBadge({
  entry,
  size = 'normal',
}: {
  entry: string;
  size?: 'normal' | 'small';
}) {
  const service = serviceOf(entry);
  const letter = (entry.trim()[0] ?? '?').toUpperCase();
  return (
    <span
      aria-hidden="true"
      className={cn(
        `service-${service ?? 'other'}`,
        'inline-grid shrink-0 place-items-center rounded-xl bg-(--service-soft) font-heading font-bold text-(--service) shadow-[inset_0_1px_0_rgb(255_255_255/0.5)]',
        size === 'small' ? 'size-7 text-sm' : 'size-9 text-base',
      )}
    >
      {letter}
    </span>
  );
}

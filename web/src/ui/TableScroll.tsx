/**
 * A table that scrolls sideways when it is wider than the screen. The
 * scrolling area can take keyboard focus, so it can be scrolled without a
 * mouse. Its name says what the table holds, apart from the section around it.
 */
import type { ReactNode } from 'react';

export function TableScroll({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div role="region" aria-label={label} tabIndex={0} className="overflow-x-auto rounded-lg">
      {children}
    </div>
  );
}

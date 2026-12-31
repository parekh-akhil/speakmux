/**
 * The header of a page, in the page's colour: its icon, its name and one
 * sentence that says what the page is for. The heading receives focus after
 * navigation, so a screen reader starts at the new page.
 */
import type { ReactNode } from 'react';
import { cn } from './cn';

export type Area =
  'home' | 'speak' | 'listen' | 'talk' | 'activity' | 'usage' | 'services' | 'routes' | 'health';

export const MAIN_HEADING_ID = 'main-heading';

export function PageHeader({
  area,
  icon,
  title,
  children,
  action,
}: {
  area: Area;
  icon: ReactNode;
  title: ReactNode;
  children?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <header
      className={cn(
        `area-${area}`,
        'relative flex flex-col gap-2.5 overflow-hidden rounded-header bg-linear-150 from-(--area-soft) to-(--sm-panel) px-6 py-7 shadow-panel tablet:px-9.5 tablet:py-8.5',
      )}
    >
      <span
        aria-hidden="true"
        className="pointer-events-none absolute -top-24 -right-16 size-72 rounded-full bg-(--area) opacity-10"
      />
      <span
        aria-hidden="true"
        className="pointer-events-none absolute right-40 -bottom-40 size-60 rounded-full bg-(--area) opacity-[0.07]"
      />
      <div className="relative flex items-center gap-4">
        <span
          aria-hidden="true"
          className="grid size-13.5 shrink-0 place-items-center rounded-[18px] bg-(--area) text-(--sm-on-primary) shadow-[inset_0_1px_0_rgb(255_255_255/0.35),0_8px_18px_-8px_var(--area)]"
        >
          {icon}
        </span>
        <h1
          id={MAIN_HEADING_ID}
          tabIndex={-1}
          className="m-0 text-3xl outline-none tablet:text-4xl"
        >
          {title}
        </h1>
      </div>
      {children ? <div className="relative max-w-2xl text-lg text-text-2">{children}</div> : null}
      {action ? <div className="relative pt-2">{action}</div> : null}
    </header>
  );
}

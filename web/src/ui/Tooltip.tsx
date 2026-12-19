/**
 * A short label shown on hover and keyboard focus. It repeats what the
 * element's own name says; it never holds the only copy of a fact.
 */
import type { ReactElement } from 'react';
import { Tooltip as AriaTooltip, TooltipTrigger } from 'react-aria-components';

/** Wraps a focusable element with a tooltip. */
export function Tooltip({ text, children }: { text: string; children: ReactElement }) {
  return (
    <TooltipTrigger delay={500}>
      {children}
      <AriaTooltip
        offset={8}
        className="sm-pop rounded-lg bg-(--sm-hero-to) px-3 py-1.5 text-sm text-(--sm-on-primary) shadow-overlay"
      >
        {text}
      </AriaTooltip>
    </TooltipTrigger>
  );
}

/**
 * A round button that shows only an icon. Its `label` is its name for
 * screen readers and its tooltip.
 */
import type { ReactNode } from 'react';
import { Button as AriaButton, type ButtonProps } from 'react-aria-components';
import { cn } from './cn';
import { Tooltip } from './Tooltip';

export interface IconButtonProps extends Omit<ButtonProps, 'className' | 'children'> {
  label: string;
  children: ReactNode;
  tone?: 'plain' | 'primary';
  className?: string;
}

/** A button with an icon and a name. */
export function IconButton({
  label,
  children,
  tone = 'plain',
  className,
  ...props
}: IconButtonProps) {
  return (
    <Tooltip text={label}>
      <AriaButton
        {...props}
        aria-label={label}
        className={cn(
          'inline-grid size-11 shrink-0 cursor-pointer place-items-center rounded-full border transition-[background,transform] duration-200 ease-sm data-[pressed]:scale-[0.94] data-[disabled]:opacity-60',
          tone === 'primary'
            ? 'border-(--sm-primary-border) bg-linear-to-b from-(--sm-primary-from) to-(--sm-primary-to) text-on-primary shadow-[0_8px_18px_-6px_var(--sm-primary-glow)]'
            : 'border-border bg-panel text-text data-[hovered]:bg-hover',
          className,
        )}
      >
        {children}
      </AriaButton>
    </Tooltip>
  );
}

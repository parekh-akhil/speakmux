/**
 * Buttons. `primary` is the one blue of the next step; there is at most one
 * on a screen. `secondary` is the everyday button, `quiet` a text-like one,
 * `danger` a secondary button for an act that removes something.
 */
import { Button as AriaButton, type ButtonProps as AriaButtonProps } from 'react-aria-components';
import { cn } from './cn';

export type ButtonVariant = 'primary' | 'secondary' | 'quiet' | 'danger';

export interface ButtonProps extends Omit<AriaButtonProps, 'className'> {
  variant?: ButtonVariant;
  size?: 'normal' | 'big';
  className?: string;
}

const base =
  'inline-flex min-h-11 cursor-pointer items-center justify-center gap-2 rounded-full border px-5 font-semibold whitespace-nowrap no-underline transition-[background,box-shadow,transform] duration-200 ease-sm data-[pressed]:scale-[0.96] data-[disabled]:cursor-not-allowed data-[disabled]:opacity-60 data-[pending]:cursor-progress';

const variants: Record<ButtonVariant, string> = {
  primary:
    'border-(--sm-primary-border) bg-linear-to-b from-(--sm-primary-from) to-(--sm-primary-to) text-on-primary shadow-[inset_0_1px_0_rgb(255_255_255/0.28),0_1px_2px_rgb(23_27_45/0.2),0_8px_18px_-6px_var(--sm-primary-glow)] data-[hovered]:from-(--sm-primary-hover-from) data-[hovered]:to-(--sm-primary-hover-to)',
  secondary:
    'border-border bg-panel text-text shadow-[var(--sm-hl),0_1px_2px_rgb(23_27_45/0.08)] data-[hovered]:bg-hover',
  quiet: 'border-transparent bg-transparent px-3 text-link data-[hovered]:bg-accent-soft',
  danger: 'border-border bg-panel text-danger data-[hovered]:bg-danger-soft',
};

/** A button. */
export function Button({
  variant = 'secondary',
  size = 'normal',
  className,
  ...props
}: ButtonProps) {
  return (
    <AriaButton
      {...props}
      className={cn(
        base,
        variants[variant],
        size === 'big' && 'min-h-14 px-8 text-lg max-[760px]:w-full',
        className,
      )}
    />
  );
}

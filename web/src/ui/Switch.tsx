/** An on and off switch with its label. */
import type { ReactNode } from 'react';
import { Switch as AriaSwitch, type SwitchProps } from 'react-aria-components';

export function Switch({
  children,
  ...props
}: Omit<SwitchProps, 'children' | 'className'> & { children: ReactNode }) {
  return (
    <AriaSwitch
      {...props}
      className="group inline-flex min-h-11 cursor-pointer items-center gap-3 font-semibold data-[disabled]:opacity-60"
    >
      <span
        aria-hidden="true"
        className="relative inline-flex h-7 w-12 shrink-0 items-center rounded-full border border-field-border bg-subtle shadow-well transition-colors duration-200 group-data-[selected]:border-(--sm-primary-border) group-data-[selected]:bg-(--sm-primary-to) group-data-[focus-visible]:outline-3 group-data-[focus-visible]:outline-offset-2 group-data-[focus-visible]:outline-focus"
      >
        <span className="ms-0.5 size-6 rounded-full bg-panel shadow-[0_1px_3px_rgb(23_27_45/0.3)] transition-transform duration-200 ease-sm group-data-[selected]:translate-x-5 rtl:group-data-[selected]:-translate-x-5" />
      </span>
      {children}
    </AriaSwitch>
  );
}

/**
 * A part of a page folded away until asked for, such as More options.
 */
import type { ReactNode } from 'react';
import { ChevronRight } from 'lucide-react';
import {
  Button,
  Disclosure as AriaDisclosure,
  DisclosurePanel,
  Heading,
} from 'react-aria-components';
import { cn } from './cn';

export function Disclosure({
  title,
  children,
  defaultExpanded,
  className,
}: {
  title: ReactNode;
  children: ReactNode;
  defaultExpanded?: boolean;
  className?: string;
}) {
  return (
    <AriaDisclosure
      defaultExpanded={defaultExpanded}
      className={cn('group flex flex-col', className)}
    >
      <Heading level={3} className="m-0 font-sans text-base font-semibold tracking-normal">
        <Button
          slot="trigger"
          className="inline-flex min-h-11 cursor-pointer items-center gap-2 rounded-xl text-link data-[hovered]:text-link-strong"
        >
          <ChevronRight
            aria-hidden="true"
            className="size-4 transition-transform duration-200 ease-sm group-data-[expanded]:rotate-90"
          />
          {title}
        </Button>
      </Heading>
      <DisclosurePanel className="sm-reveal pt-2">{children}</DisclosurePanel>
    </AriaDisclosure>
  );
}

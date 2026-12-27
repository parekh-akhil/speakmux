/**
 * A dialog over the page. Focus moves into it and back when it closes;
 * Escape closes it; the page behind cannot be reached meanwhile. One that is
 * taller than the window scrolls.
 */
import type { ReactNode } from 'react';
import { Dialog as AriaDialog, Heading, Modal, ModalOverlay } from 'react-aria-components';

export function Dialog({
  title,
  children,
  isOpen,
  onOpenChange,
  isDismissable = true,
}: {
  title: ReactNode;
  children: ReactNode | ((close: () => void) => ReactNode);
  isOpen: boolean;
  onOpenChange: (open: boolean) => void;
  isDismissable?: boolean;
}) {
  return (
    <ModalOverlay
      isOpen={isOpen}
      onOpenChange={onOpenChange}
      isDismissable={isDismissable}
      className="fixed inset-0 z-50 grid place-items-center overflow-y-auto bg-[rgb(14_17_28/0.45)] p-4 backdrop-blur-[2px]"
    >
      <Modal className="sm-pop w-full max-w-lg rounded-panel bg-panel p-6 shadow-overlay">
        <AriaDialog className="flex flex-col gap-4 outline-none">
          {({ close }) => (
            <>
              <Heading slot="title" className="text-xl">
                {title}
              </Heading>
              {typeof children === 'function' ? children(close) : children}
            </>
          )}
        </AriaDialog>
      </Modal>
    </ModalOverlay>
  );
}

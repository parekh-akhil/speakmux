/**
 * Short messages that confirm something happened, such as "Text copied".
 * They are announced politely, never take focus, stay while the pointer or
 * focus is on them, and can be closed. Nothing important lives only in a
 * toast: the page shows the same result itself.
 */
import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { X } from 'lucide-react';
import { useLingui } from '@lingui/react/macro';
import { cn } from './cn';

interface ToastItem {
  id: number;
  text: string;
  tone: 'ok' | 'bad' | 'info';
}

interface ToastApi {
  show: (text: string, tone?: ToastItem['tone']) => void;
}

const ToastContext = createContext<ToastApi>({ show: () => undefined });

/** How long a toast stays when nothing holds it. */
const TOAST_MS = 6000;

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<ToastItem[]>([]);
  const next = useRef(1);
  const timers = useRef(new Map<number, number>());

  const dismiss = useCallback((id: number) => {
    window.clearTimeout(timers.current.get(id));
    timers.current.delete(id);
    setItems((all) => all.filter((item) => item.id !== id));
  }, []);

  const schedule = useCallback(
    (id: number) => {
      window.clearTimeout(timers.current.get(id));
      timers.current.set(
        id,
        window.setTimeout(() => dismiss(id), TOAST_MS),
      );
    },
    [dismiss],
  );

  const api = useMemo<ToastApi>(
    () => ({
      show: (text, tone = 'ok') => {
        const id = next.current++;
        setItems((all) => [...all.slice(-2), { id, text, tone }]);
        schedule(id);
      },
    }),
    [schedule],
  );

  return (
    <ToastContext value={api}>
      {children}
      <ToastRegion
        items={items}
        onDismiss={dismiss}
        onHold={(id) => window.clearTimeout(timers.current.get(id))}
        onRelease={schedule}
      />
    </ToastContext>
  );
}

function ToastRegion({
  items,
  onDismiss,
  onHold,
  onRelease,
}: {
  items: ToastItem[];
  onDismiss: (id: number) => void;
  onHold: (id: number) => void;
  onRelease: (id: number) => void;
}) {
  const { t } = useLingui();
  return (
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none fixed inset-x-0 bottom-[calc(env(safe-area-inset-bottom)+5.5rem)] z-40 flex flex-col items-center gap-2 px-4 tablet:bottom-6"
    >
      {items.map((item) => (
        <div
          key={item.id}
          onPointerEnter={() => onHold(item.id)}
          onPointerLeave={() => onRelease(item.id)}
          onFocus={() => onHold(item.id)}
          onBlur={() => onRelease(item.id)}
          className={cn(
            'sm-pop pointer-events-auto flex min-h-12 items-center gap-3 rounded-full bg-(--sm-hero-to) py-1.5 ps-5 pe-1.5 text-(--sm-on-primary) shadow-overlay',
            item.tone === 'bad' && 'bg-(--sm-danger)',
          )}
        >
          <span>{item.text}</span>
          <button
            type="button"
            aria-label={t`Close`}
            onClick={() => onDismiss(item.id)}
            className="grid size-11 cursor-pointer place-items-center rounded-full hover:bg-[rgb(255_255_255/0.12)]"
          >
            <X aria-hidden="true" className="size-4" />
          </button>
        </div>
      ))}
    </div>
  );
}

/** Shows a toast. */
export function useToast(): ToastApi {
  return useContext(ToastContext);
}

/**
 * The frame of Setup and Sign in: the brand, one panel in the middle, and
 * the theme. No menu, because nothing else is open before signing in.
 */
import type { ReactNode } from 'react';
import { AudioLines } from 'lucide-react';
import { ThemeCycleButton } from '../../app/ThemeSwitch';

export function AuthLayout({ children }: { children: ReactNode }) {
  return (
    <div className="min-h-dvh bg-page text-text">
      <div className="mx-auto flex min-h-dvh max-w-lg flex-col gap-6 px-4 py-8">
        <header className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <span
              aria-hidden="true"
              className="grid size-10 place-items-center rounded-2xl bg-linear-150 from-(--sm-hero-from) to-(--sm-hero-to) text-(--sm-on-primary) shadow-raised"
            >
              <AudioLines className="size-5" />
            </span>
            <span className="font-heading text-xl font-bold">speakmux</span>
          </div>
          <ThemeCycleButton />
        </header>
        <main id="main" tabIndex={-1} className="flex flex-1 flex-col justify-center outline-none">
          {children}
        </main>
      </div>
    </div>
  );
}

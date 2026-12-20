import { useEffect } from 'react';

/** Sets the browser tab's title to the page's name. */
export function useTitle(title: string): void {
  useEffect(() => {
    document.title = `${title} · speakmux`;
  }, [title]);
}

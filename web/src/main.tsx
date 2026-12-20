import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { RouterProvider } from '@tanstack/react-router';
import './styles/app.css';
import { makeQueryClient, Providers } from './app/providers';
import { makeRouter } from './app/router';
import { activateLocale, storedLocale } from './i18n';

const rootElement = document.getElementById('root');
if (rootElement === null) {
  throw new Error('Missing #root element in index.html');
}

const queryClient = makeQueryClient();
const router = makeRouter(queryClient);

const render = (root: HTMLElement) =>
  createRoot(root).render(
    <StrictMode>
      <Providers client={queryClient}>
        <RouterProvider router={router} />
      </Providers>
    </StrictMode>,
  );

const locale = storedLocale();
if (locale === 'en') {
  render(rootElement);
} else {
  void activateLocale(locale).finally(() => render(rootElement));
}

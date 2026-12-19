/**
 * Every story runs inside the same providers as the page, with a switch for
 * the theme and one for the pseudo language, which shows text that was not
 * marked for translation and text that grows too long.
 */
import { useEffect, type ReactNode } from 'react';
import type { Decorator, Preview } from '@storybook/react-vite';
import { Providers, makeQueryClient } from '../src/app/providers';
import { activateLocale, type Locale } from '../src/i18n';
import '../src/styles/app.css';

const client = makeQueryClient();

function PageFrame({
  theme,
  locale,
  children,
}: {
  theme: 'light' | 'dark';
  locale: Locale;
  children: ReactNode;
}) {
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);
  useEffect(() => {
    void activateLocale(locale);
  }, [locale]);
  return (
    <Providers client={client}>
      <div className="bg-page p-6 font-sans text-text">{children}</div>
    </Providers>
  );
}

const withPage: Decorator = (Story, context) => (
  <PageFrame
    theme={context.globals.theme as 'light' | 'dark'}
    locale={context.globals.locale as Locale}
  >
    <Story />
  </PageFrame>
);

const preview: Preview = {
  decorators: [withPage],
  globalTypes: {
    theme: {
      description: 'Light or dark',
      toolbar: { title: 'Theme', icon: 'mirror', items: ['light', 'dark'], dynamicTitle: true },
    },
    locale: {
      description: 'English, or pseudo text to find untranslated words',
      toolbar: { title: 'Language', icon: 'globe', items: ['en', 'pseudo'], dynamicTitle: true },
    },
  },
  initialGlobals: { theme: 'light', locale: 'en' },
  parameters: {
    layout: 'fullscreen',
    controls: { expanded: true },
    a11y: { test: 'error' },
  },
};

export default preview;

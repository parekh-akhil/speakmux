/**
 * The frame of every page: the menu, the main area and the messages that
 * concern the whole page. On a desktop the menu is a sidebar, which can be
 * collapsed to a rail of icons; on a tablet it is that rail, and on a phone a
 * bar at the top and a tab bar at the bottom. The theme is at the top right.
 */
import { useEffect, useState, type ReactNode } from 'react';
import { Button as AriaButton } from 'react-aria-components';
import { Link, useRouter } from '@tanstack/react-router';
import { useLingui } from '@lingui/react/macro';
import { Trans } from '@lingui/react/macro';
import { AudioLines, Menu, PanelLeftClose, PanelLeftOpen } from 'lucide-react';
import { useHealth } from '../api/queries';
import { Dialog } from '../ui/Dialog';
import { IconButton } from '../ui/IconButton';
import { Notice } from '../ui/Notice';
import { MAIN_HEADING_ID } from '../ui/PageHeader';
import { cn } from '../ui/cn';
import { NAV } from './nav';
import { SignOutButton, SignOutIconButton } from './SignOut';
import { useSidebarCollapsed } from './sidebar';
import { ThemeCycleButton } from './ThemeSwitch';

export function Shell({ children }: { children: ReactNode }) {
  useFocusOnNavigation();
  return (
    <div className="min-h-dvh tablet:grid tablet:grid-cols-[96px_minmax(0,1fr)] wide:grid-cols-[272px_minmax(0,1fr)]">
      <SkipLink />
      <TopBar />
      <Sidebar />
      <div className="mx-auto flex w-full max-w-[1240px] min-w-0 flex-col gap-6 px-4 pt-4 pb-28 tablet:px-[clamp(16px,3vw,40px)] tablet:pt-4 tablet:pb-16">
        <div className="-mb-2 hidden justify-end tablet:flex">
          <ThemeCycleButton />
        </div>
        <GatewayBanner />
        <main id="main" className="sm-stage flex flex-col gap-6 outline-none" tabIndex={-1}>
          {children}
        </main>
      </div>
      <TabBar />
    </div>
  );
}

function SkipLink() {
  return (
    <a
      href="#main"
      onClick={(event) => {
        event.preventDefault();
        document.getElementById('main')?.focus();
      }}
      className="sr-only rounded-full bg-panel px-5 py-3 font-semibold shadow-overlay focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50"
    >
      <Trans>Skip to the page</Trans>
    </a>
  );
}

/**
 * Moves focus to the new page's heading after each navigation, once the
 * page has rendered, so a screen reader starts there. Not on the first load.
 */
function useFocusOnNavigation() {
  const router = useRouter();
  useEffect(
    () =>
      router.subscribe('onRendered', (event) => {
        if (event.fromLocation && event.fromLocation.pathname !== event.toLocation.pathname) {
          requestAnimationFrame(() => document.getElementById(MAIN_HEADING_ID)?.focus());
        }
      }),
    [router],
  );
}

function Brand({ compact = false }: { compact?: boolean }) {
  const health = useHealth();
  const state = health.data === undefined ? 'checking' : health.data ? 'running' : 'down';
  return (
    <div className={cn('flex items-center gap-3', compact && 'flex-col gap-1.5')}>
      <span
        aria-hidden="true"
        className="grid size-10 shrink-0 place-items-center rounded-2xl bg-linear-150 from-(--sm-hero-from) to-(--sm-hero-to) text-(--sm-on-primary) shadow-raised"
      >
        <AudioLines className="size-5" />
      </span>
      <div className={cn('flex flex-col leading-tight', compact && 'items-center text-center')}>
        <span className={cn('font-heading text-xl font-bold', compact && 'sr-only')}>speakmux</span>
        <span className="inline-flex items-center gap-1.5 text-sm font-semibold">
          <span
            aria-hidden="true"
            className={cn(
              'size-2 rounded-full',
              state === 'running' && 'bg-(--sm-services)',
              state === 'down' && 'bg-(--sm-danger)',
              state === 'checking' && 'bg-(--sm-dashed)',
            )}
          />
          <span
            className={cn(
              state === 'running' && 'text-ok',
              state === 'down' && 'text-bad',
              state === 'checking' && 'text-text-2',
              compact && 'sr-only',
            )}
          >
            {state === 'running' ? (
              <Trans>Running</Trans>
            ) : state === 'down' ? (
              <Trans>Not answering</Trans>
            ) : (
              <Trans>Checking</Trans>
            )}
          </span>
        </span>
      </div>
    </div>
  );
}

const SIDEBAR_ID = 'sidebar';

function Sidebar() {
  const { t, i18n } = useLingui();
  return (
    <aside
      id={SIDEBAR_ID}
      className="sticky top-4 hidden h-[calc(100dvh-2rem)] flex-col gap-4 self-start p-4 tablet:flex"
    >
      <div className="scrollbar-none flex h-full flex-col gap-4 overflow-y-auto overscroll-contain rounded-panel bg-panel px-3 py-5 shadow-panel wide:px-4">
        <div className="flex items-start justify-between gap-2 rail:flex-col rail:items-center">
          <div className="hidden wide:block">
            <Brand />
          </div>
          <div className="wide:hidden">
            <Brand compact />
          </div>
          <CollapseButton />
        </div>
        <nav aria-label={t`Main`} className="flex flex-col gap-1">
          {NAV.map((item, index) => {
            const label = i18n._(item.label);
            const groupLabel = item.group ? i18n._(item.group) : null;
            const previous = NAV[index - 1]?.group;
            const group = previous ? i18n._(previous) : null;
            const heading =
              groupLabel !== null && groupLabel !== group ? (
                <p className="mt-4 mb-1 hidden px-3 text-sm font-semibold text-text-2 wide:block">
                  {groupLabel}
                </p>
              ) : null;
            const Icon = item.icon;
            return (
              <div key={item.to}>
                {heading}
                <Link
                  to={item.to}
                  activeOptions={{ exact: item.to === '/' }}
                  className={cn(
                    `area-${item.area}`,
                    'group flex min-h-12 items-center gap-3 rounded-2xl px-2.5 font-semibold text-nav no-underline transition-[background,color] duration-200 hover:bg-hover hover:text-text aria-[current=page]:bg-(--area-soft) aria-[current=page]:text-(--area-ink) rail:justify-center',
                  )}
                >
                  <span
                    aria-hidden="true"
                    className="grid size-8 shrink-0 place-items-center rounded-[10px] bg-(--area-soft) text-(--area-ink) transition-transform duration-200 ease-sm group-hover:scale-110 group-hover:-rotate-6 group-aria-[current=page]:bg-(--area) group-aria-[current=page]:text-(--sm-on-primary)"
                  >
                    <Icon className="size-4.5" />
                  </span>
                  <span className="rail:sr-only">{label}</span>
                </Link>
              </div>
            );
          })}
        </nav>
        <div className="mt-auto flex flex-col gap-2 rail:items-center">
          <div className="hidden wide:flex wide:flex-col">
            <SignOutButton />
          </div>
          <div className="wide:hidden">
            <SignOutIconButton />
          </div>
        </div>
      </div>
    </aside>
  );
}

/**
 * Collapses the desktop sidebar to a rail of icons, or widens it again. The
 * choice is kept for the next visit. A tablet always has the rail, so the
 * button is on a desktop only.
 */
function CollapseButton() {
  const { t } = useLingui();
  const [collapsed, setCollapsed] = useSidebarCollapsed();
  const Icon = collapsed ? PanelLeftOpen : PanelLeftClose;
  return (
    <IconButton
      label={t`Full menu`}
      aria-expanded={!collapsed}
      aria-controls={SIDEBAR_ID}
      onPress={() => setCollapsed(!collapsed)}
      className="hidden desktop:inline-grid"
    >
      <Icon aria-hidden="true" className="size-5" />
    </IconButton>
  );
}

function TopBar() {
  return (
    <div className="sticky top-0 z-30 flex items-center justify-between gap-3 bg-page/90 px-4 py-3 backdrop-blur tablet:hidden">
      <Brand />
      <ThemeCycleButton />
    </div>
  );
}

function TabBar() {
  const { t, i18n } = useLingui();
  return (
    <nav
      aria-label={t`Main`}
      className="fixed inset-x-0 bottom-0 z-30 border-t border-hairline bg-panel/95 pb-[env(safe-area-inset-bottom)] backdrop-blur tablet:hidden"
    >
      <ul className="m-0 flex list-none justify-around p-1">
        {NAV.filter((item) => item.tab).map((item) => {
          const Icon = item.icon;
          return (
            <li key={item.to} className="flex-1">
              <Link
                to={item.to}
                activeOptions={{ exact: item.to === '/' }}
                className={cn(
                  `area-${item.area}`,
                  'flex min-h-14 flex-col items-center justify-center gap-0.5 rounded-2xl text-xs font-semibold text-nav no-underline aria-[current=page]:text-(--area-ink)',
                )}
              >
                <Icon aria-hidden="true" className="size-5" />
                {i18n._(item.label)}
              </Link>
            </li>
          );
        })}
        <li className="flex-1">
          <MoreButton />
        </li>
      </ul>
    </nav>
  );
}

/** The pages the tab bar has no room for, and Sign out, in a sheet. */
function MoreButton() {
  const { t, i18n } = useLingui();
  const [open, setOpen] = useState(false);
  return (
    <>
      <AriaButton
        onPress={() => setOpen(true)}
        className="flex min-h-14 w-full cursor-pointer flex-col items-center justify-center gap-0.5 rounded-2xl text-xs font-semibold text-nav"
      >
        <Menu aria-hidden="true" className="size-5" />
        <Trans>More</Trans>
      </AriaButton>
      <Dialog title={t`More`} isOpen={open} onOpenChange={setOpen}>
        {(close) => (
          <div className="flex flex-col gap-4">
            <nav aria-label={t`More pages`}>
              <ul className="m-0 flex list-none flex-col gap-1 p-0">
                {NAV.filter((item) => !item.tab).map((item) => {
                  const Icon = item.icon;
                  return (
                    <li key={item.to}>
                      <Link
                        to={item.to}
                        onClick={close}
                        className={cn(
                          `area-${item.area}`,
                          'flex min-h-12 items-center gap-3 rounded-2xl px-2.5 font-semibold text-nav no-underline hover:bg-hover aria-[current=page]:bg-(--area-soft) aria-[current=page]:text-(--area-ink)',
                        )}
                      >
                        <span
                          aria-hidden="true"
                          className="grid size-8 place-items-center rounded-[10px] bg-(--area-soft) text-(--area-ink)"
                        >
                          <Icon className="size-4.5" />
                        </span>
                        {i18n._(item.label)}
                      </Link>
                    </li>
                  );
                })}
              </ul>
            </nav>
            <SignOutButton />
          </div>
        )}
      </Dialog>
    </>
  );
}

function GatewayBanner() {
  const health = useHealth();
  if (health.data !== false) return null;
  return (
    <Notice tone="warn" title={<Trans>The gateway is not answering</Trans>}>
      <Trans>
        It may have stopped, or this page lost its connection. The page keeps trying and will carry
        on when the gateway answers again.
      </Trans>
    </Notice>
  );
}

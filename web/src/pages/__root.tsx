import { useEffect } from 'react';
import { useQuery } from '@tanstack/react-query';
import {
  createRootRouteWithContext,
  Outlet,
  redirect,
  useLocation,
  useNavigate,
} from '@tanstack/react-router';
import { sessionQuery, type SessionState } from '../api/admin';
import { NotFound } from '../app/RouteError';
import type { RouterContext } from '../app/router';
import { Shell } from '../app/Shell';
import { AuthLayout } from '../features/auth/AuthLayout';

/** The pages open before signing in. */
const OPEN = new Set(['/setup', '/sign-in']);

/**
 * Where a browser with `session` belongs, when not at `path`: Setup while no
 * password is set, Sign in while it is not signed in, and away from both
 * once it is.
 */
function elsewhere(session: SessionState, path: string, href: string) {
  if (!session.set_up) {
    return path === '/setup' ? null : redirect({ to: '/setup' });
  }
  if (!session.signed_in) {
    if (path === '/sign-in') return null;
    const back = OPEN.has(path) || path === '/' ? undefined : href;
    return redirect({ to: '/sign-in', search: { redirect: back } });
  }
  return OPEN.has(path) ? redirect({ to: '/' }) : null;
}

export const Route = createRootRouteWithContext<RouterContext>()({
  beforeLoad: async ({ context, location }) => {
    let session: SessionState;
    try {
      session = await context.queryClient.ensureQueryData(sessionQuery);
    } catch {
      // The gateway did not answer; the page says so and keeps trying.
      return;
    }
    const move = elsewhere(session, location.pathname, location.href);
    if (move) throw move;
  },
  component: Root,
  notFoundComponent: NotFound,
});

function Root() {
  const location = useLocation();
  const navigate = useNavigate();
  const session = useQuery(sessionQuery);
  const open = OPEN.has(location.pathname);
  // A session that ends while a page is open, by sign-out or because it
  // ran out, takes the browser to Sign in.
  const ended = session.data?.set_up === true && !session.data.signed_in && !open;
  useEffect(() => {
    if (ended) void navigate({ to: '/sign-in', search: { redirect: location.href } });
  }, [ended, navigate, location.href]);
  if (open) {
    return (
      <AuthLayout>
        <Outlet />
      </AuthLayout>
    );
  }
  return (
    <Shell>
      <Outlet />
    </Shell>
  );
}

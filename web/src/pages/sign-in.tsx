import { createFileRoute } from '@tanstack/react-router';
import { SignInPage } from '../features/auth/SignInPage';

/** Where to go after signing in: a path of this page only, never another site. */
function safePath(value: unknown): string | undefined {
  return typeof value === 'string' && /^\/(?![/\\])/.test(value) ? value : undefined;
}

export const Route = createFileRoute('/sign-in')({
  validateSearch: (search: Record<string, unknown>): { redirect?: string } => ({
    redirect: safePath(search.redirect),
  }),
  component: function SignIn() {
    const { redirect } = Route.useSearch();
    return <SignInPage redirect={redirect} />;
  },
});

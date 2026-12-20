/** Signing out: the session ends, and the page goes to Sign in. */
import { useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { useQueryClient } from '@tanstack/react-query';
import { useNavigate } from '@tanstack/react-router';
import { LogOut } from 'lucide-react';
import { sessionQuery, signOut } from '../api/admin';
import { Button } from '../ui/Button';
import { IconButton } from '../ui/IconButton';
import { useToast } from '../ui/Toast';

/** Signs out and moves to Sign in; a failure is told in a toast. */
function useSignOut() {
  const { t } = useLingui();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const run = async () => {
    setBusy(true);
    try {
      // Marking the session ended first stops every admin query, so none
      // asks the gateway once it has ended.
      await queryClient.cancelQueries({ queryKey: ['admin'] });
      const before = queryClient.getQueryData(sessionQuery.queryKey);
      queryClient.setQueryData(sessionQuery.queryKey, { set_up: true, signed_in: false });
      try {
        await signOut();
      } catch (error) {
        queryClient.setQueryData(sessionQuery.queryKey, before);
        throw error;
      }
      await navigate({ to: '/sign-in' });
      for (const queryKey of [['admin'], ['models'], ['voices']]) {
        queryClient.removeQueries({ queryKey });
      }
    } catch {
      toast.show(t`Signing out did not work. Try again.`, 'bad');
    } finally {
      setBusy(false);
    }
  };
  return { busy, run };
}

/** A full button, for the sidebar and the More sheet. */
export function SignOutButton() {
  const { busy, run } = useSignOut();
  return (
    <Button variant="quiet" onPress={() => void run()} isDisabled={busy} className="justify-start">
      <LogOut aria-hidden="true" className="size-4" />
      <Trans>Sign out</Trans>
    </Button>
  );
}

/** An icon button, for the tablet rail. */
export function SignOutIconButton() {
  const { t } = useLingui();
  const { busy, run } = useSignOut();
  return (
    <IconButton label={t`Sign out`} onPress={() => void run()} isDisabled={busy}>
      <LogOut aria-hidden="true" className="size-5" />
    </IconButton>
  );
}

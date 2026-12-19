/**
 * Sign in with the admin password. A wrong password says so; after several
 * the gateway asks to wait, and the page says for how long.
 */
import { useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { useQueryClient } from '@tanstack/react-query';
import { useRouter } from '@tanstack/react-router';
import { LogIn } from 'lucide-react';
import { retryAfter, signIn } from '../../api/admin';
import { GatewayError } from '../../api/gateway';
import { useTitle } from '../../app/useTitle';
import { Button } from '../../ui/Button';
import { Notice } from '../../ui/Notice';
import { Panel } from '../../ui/Panel';
import { Spinner } from '../../ui/Spinner';
import { PasswordField } from './PasswordField';

export function SignInPage({ redirect }: { redirect: string | undefined }) {
  const { t } = useLingui();
  useTitle(t`Sign in`);
  const queryClient = useQueryClient();
  const router = useRouter();
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy || password === '') return;
    setBusy(true);
    setError(null);
    try {
      await signIn(password);
      queryClient.setQueryData(['session'], { set_up: true, signed_in: true });
      queryClient.removeQueries({ queryKey: ['admin'] });
      // The way back is a path of this page, checked by the route.
      router.history.push(redirect ?? '/');
    } catch (caught) {
      setError(caught);
      setBusy(false);
    }
  };

  const wrong = error instanceof GatewayError && error.code === 'wrong_password';
  const wait = retryAfter(error);
  return (
    <Panel className="gap-5 p-6 tablet:p-8">
      <div className="flex flex-col gap-1">
        <h1 id="main-heading" tabIndex={-1} className="m-0 text-3xl outline-none">
          <Trans>Sign in</Trans>
        </h1>
        <p className="text-text-2">
          <Trans>Use the admin password of this gateway.</Trans>
        </p>
      </div>
      <form className="flex flex-col gap-5" onSubmit={(event) => void submit(event)}>
        <PasswordField
          label={t`Admin password`}
          value={password}
          onChange={(value) => {
            setPassword(value);
            if (wrong) setError(null);
          }}
          isNew={false}
          autoFocus
          errorMessage={wrong ? t`That is not the admin password.` : undefined}
        />
        {wait !== null ? (
          <Notice tone="warn" title={<Trans>Too many tries</Trans>}>
            <Trans>Wait {wait} seconds, then try again.</Trans>
          </Notice>
        ) : null}
        {error !== null && !wrong && wait === null ? (
          <Notice tone="bad" title={<Trans>Signing in did not work</Trans>}>
            {error instanceof GatewayError && error.code === 'network' ? (
              <Trans>The gateway did not answer. Check that it is running.</Trans>
            ) : (
              <Trans>Try again in a moment.</Trans>
            )}
          </Notice>
        ) : null}
        <Button type="submit" variant="primary" size="big" isDisabled={busy}>
          {busy ? <Spinner className="size-5" /> : <LogIn aria-hidden="true" className="size-5" />}
          <Trans>Sign in</Trans>
        </Button>
      </form>
      <p className="text-sm text-text-2">
        <Trans>
          Lost the password? On the computer that runs the gateway, run{' '}
          <code className="whitespace-nowrap">speakmux admin reset-password</code> and type a new
          one.
        </Trans>
      </p>
    </Panel>
  );
}

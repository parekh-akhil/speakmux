/**
 * Choose the admin password, with the code from the link that `speakmux
 * serve` printed. The code is in the link's fragment, which the browser
 * never sends; the page reads it once and takes it out of the address bar
 * and the history.
 */
import { useEffect, useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { useQueryClient } from '@tanstack/react-query';
import { useNavigate } from '@tanstack/react-router';
import { KeyRound } from 'lucide-react';
import { retryAfter, setUp } from '../../api/admin';
import { GatewayError } from '../../api/gateway';
import { useTitle } from '../../app/useTitle';
import { Button } from '../../ui/Button';
import { CodeBlock } from '../../ui/CodeBlock';
import { Notice } from '../../ui/Notice';
import { Panel } from '../../ui/Panel';
import { Spinner } from '../../ui/Spinner';
import { PasswordField } from './PasswordField';
import { MAX_PASSWORD_CHARS, MIN_PASSWORD_CHARS, charCount } from './rules';

/** Reads the setup code from the address, once, and removes it from there. */
function takeCode(): string | null {
  const fragment = new URLSearchParams(window.location.hash.replace(/^#/, ''));
  const code = fragment.get('code');
  if (code !== null) {
    window.history.replaceState(window.history.state, '', window.location.pathname);
  }
  return code;
}

export function SetupPage() {
  const { t } = useLingui();
  useTitle(t`Set up`);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const [code] = useState(takeCode);
  const [password, setPassword] = useState('');
  const [tried, setTried] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  useEffect(() => document.getElementById('main-heading')?.focus(), []);

  const count = charCount(password);
  const local =
    count < MIN_PASSWORD_CHARS
      ? t`Use at least ${MIN_PASSWORD_CHARS} characters.`
      : count > MAX_PASSWORD_CHARS
        ? t`Use at most ${MAX_PASSWORD_CHARS} characters.`
        : null;
  const weak = error instanceof GatewayError && error.code === 'weak_password' ? error : null;
  const fieldError = tried && local !== null ? local : (weak?.message ?? undefined);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    setTried(true);
    if (busy || code === null || local !== null) return;
    setBusy(true);
    setError(null);
    try {
      await setUp(code, password);
      queryClient.setQueryData(['session'], { set_up: true, signed_in: true });
      await navigate({ to: '/' });
    } catch (caught) {
      setError(caught);
      setBusy(false);
    }
  };

  if (code === null) {
    return (
      <Panel className="gap-4 p-6 tablet:p-8">
        <h1 id="main-heading" tabIndex={-1} className="m-0 text-3xl outline-none">
          <Trans>Open the setup link</Trans>
        </h1>
        <p className="text-text-2">
          <Trans>
            No admin password is set yet. When the gateway starts, it prints a setup link in the
            terminal. Open that link on this computer to choose the password.
          </Trans>
        </p>
        <p className="text-text-2">
          <Trans>Lost the link, or is it more than an hour old? Start the gateway again:</Trans>
        </p>
        <CodeBlock label={t`In a terminal`} code="speakmux serve" />
      </Panel>
    );
  }

  const invalid = error instanceof GatewayError && error.code === 'setup_code_invalid';
  const wait = retryAfter(error);
  return (
    <Panel className="gap-5 p-6 tablet:p-8">
      <div className="flex flex-col gap-1">
        <h1 id="main-heading" tabIndex={-1} className="m-0 text-3xl outline-none">
          <Trans>Choose the admin password</Trans>
        </h1>
        <p className="text-text-2">
          <Trans>
            It opens this page, where you try voices and see how the gateway is doing. Apps keep
            using their gateway keys.
          </Trans>
        </p>
      </div>
      <form className="flex flex-col gap-5" onSubmit={(event) => void submit(event)} noValidate>
        <PasswordField
          label={t`New admin password`}
          value={password}
          onChange={setPassword}
          isNew
          autoFocus
          hint={
            <Trans>
              At least {MIN_PASSWORD_CHARS} characters. A few words with spaces are easy to remember
              and hard to guess. A password manager works too.
            </Trans>
          }
          errorMessage={fieldError}
        />
        {invalid ? (
          <Notice tone="bad" title={<Trans>This setup link no longer works</Trans>}>
            <Trans>
              It was used already, or it is more than an hour old. Start the gateway again with
              speakmux serve for a new link.
            </Trans>
          </Notice>
        ) : null}
        {wait !== null ? (
          <Notice tone="warn" title={<Trans>Too many tries</Trans>}>
            <Trans>Wait {wait} seconds, then try again.</Trans>
          </Notice>
        ) : null}
        {error !== null && !invalid && weak === null && wait === null ? (
          <Notice tone="bad" title={<Trans>Saving the password did not work</Trans>}>
            <Trans>Try again in a moment.</Trans>
          </Notice>
        ) : null}
        <Button type="submit" variant="primary" size="big" isDisabled={busy}>
          {busy ? (
            <Spinner className="size-5" />
          ) : (
            <KeyRound aria-hidden="true" className="size-5" />
          )}
          <Trans>Save and sign in</Trans>
        </Button>
      </form>
    </Panel>
  );
}

/**
 * A plain fix for each kind of problem the gateway reports about its
 * settings file. The gateway's own message stays beside it, because it names
 * the exact value; this says what to do in words anyone can follow.
 */
import { Trans } from '@lingui/react/macro';
import { Link } from '@tanstack/react-router';
import type { ReactNode } from 'react';

export function problemFix(code: string): ReactNode {
  switch (code) {
    case 'unreadable':
      return <Trans>The gateway cannot open the file. Check that it exists and can be read.</Trans>;
    case 'syntax':
      return (
        <Trans>
          The file is not valid TOML here. Look for a missing quote, bracket or equals sign.
        </Trans>
      );
    case 'unknown_key':
      return (
        <Trans>This setting is not one speakmux knows. Check its spelling, or remove it.</Trans>
      );
    case 'missing_key':
      return <Trans>A required setting is missing here. Add it.</Trans>;
    case 'wrong_type':
      return <Trans>The value is the wrong kind, such as text where a number belongs.</Trans>;
    case 'out_of_range':
    case 'exceeds_limit':
      return <Trans>The value is outside what is allowed. Pick one within the limits shown.</Trans>;
    case 'secret_not_set':
    case 'no_credentials':
    case 'no_keys':
      return (
        <Trans>
          A key the file needs is not set. Set its environment variable, then start the gateway
          again.
        </Trans>
      );
    case 'unknown_provider':
    case 'invalid_target':
      return (
        <Trans>
          A route names a service the file does not have. Add the service, or fix the name.
        </Trans>
      );
    case 'duplicate':
      return <Trans>Two entries share a name. Give each its own.</Trans>;
    case 'auth_required':
      return (
        <Trans>
          The gateway listens beyond this computer, so apps need a gateway key. Add one.
        </Trans>
      );
    default:
      return null;
  }
}

/** What a warning means for whoever reads the page. */
export function warningFix(code: string): ReactNode {
  switch (code) {
    case 'unlisted_model':
      return (
        <Trans>
          The service does not list this model. It may still work, but check the name is right.
        </Trans>
      );
    case 'wrong_side':
      return (
        <Trans>
          This model works the other way round, such as speaking in a route that listens.
        </Trans>
      );
    case 'model_not_offered':
      return (
        <>
          <Trans>
            The key&apos;s last test did not list this model, so requests may fail. Test the key
            again on Services, or pick a model it can use.
          </Trans>{' '}
          <Link
            to="/routes"
            className="font-semibold text-link no-underline hover:text-link-strong"
          >
            <Trans>Change it on Routes</Trans>
          </Link>
        </>
      );
    default:
      return null;
  }
}

/** Why a target rests. */
export function restCause(cause: string | null | undefined): ReactNode {
  switch (cause) {
    case 'quota':
      return <Trans>The service says its limit is used up.</Trans>;
    case 'rejected_key':
      return <Trans>The service turned the key down. Check the key.</Trans>;
    default:
      return <Trans>It failed several times in a row.</Trans>;
  }
}

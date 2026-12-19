/**
 * What a page shows when it breaks: the menu keeps working, and the page
 * says so in plain words with a way to try again.
 */
import { Trans } from '@lingui/react/macro';
import { useRouter, type ErrorComponentProps } from '@tanstack/react-router';
import { Button } from '../ui/Button';
import { Disclosure } from '../ui/Disclosure';
import { Notice } from '../ui/Notice';
import { Panel } from '../ui/Panel';

export function RouteError({ error, reset }: ErrorComponentProps) {
  const router = useRouter();
  return (
    <Panel>
      <Notice tone="bad" title={<Trans>This page stopped working</Trans>}>
        <Trans>Nothing was lost. Try again, or open another page from the menu.</Trans>
      </Notice>
      <div>
        <Button
          variant="primary"
          onPress={() => {
            reset();
            void router.invalidate();
          }}
        >
          <Trans>Try again</Trans>
        </Button>
      </div>
      <Disclosure title={<Trans>Details for developers</Trans>}>
        <pre className="overflow-x-auto rounded-2xl bg-subtle p-4 text-sm">
          {error instanceof Error ? error.message : String(error)}
        </pre>
      </Disclosure>
    </Panel>
  );
}

export function NotFound() {
  return (
    <Panel>
      <h1 id="main-heading" tabIndex={-1} className="m-0 text-2xl outline-none">
        <Trans>There is no page here</Trans>
      </h1>
      <p className="text-text-2">
        <Trans>
          The address may be mistyped, or the page may have moved. The menu has every page.
        </Trans>
      </p>
    </Panel>
  );
}

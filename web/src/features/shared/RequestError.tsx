/** An error answer of one request, in plain words, with what happened before it. */
import { Trans, useLingui } from '@lingui/react/macro';
import { GatewayError } from '../../api/gateway';
import { Disclosure } from '../../ui/Disclosure';
import { Notice } from '../../ui/Notice';
import { ownReason, reason } from './explain';
import { WhatHappened } from './WhatHappened';

export function RequestError({ error }: { error: unknown }) {
  const { i18n } = useLingui();
  const gateway = error instanceof GatewayError ? error : null;
  const why = gateway ? i18n._(reason(gateway.code)) : null;
  const own = gateway ? ownReason(gateway) : null;
  return (
    <div className="flex flex-col gap-3">
      <Notice tone="bad" title={<Trans>This did not work</Trans>}>
        {why ? (
          <>
            <p className="m-0">
              <Trans>The gateway says {why}.</Trans>
            </p>
            {own ? (
              <p className="m-0">
                <Trans>
                  Its reason: <span lang="en">{own}</span>.
                </Trans>
              </p>
            ) : null}
          </>
        ) : (
          <Trans>Something went wrong in the page.</Trans>
        )}
      </Notice>
      {gateway?.routing ? <WhatHappened routing={gateway.routing} /> : null}
      <Disclosure title={<Trans>Details for developers</Trans>}>
        <p className="font-mono text-sm break-words text-text-2">
          {gateway ? `${gateway.status} ${gateway.code}: ${gateway.message}` : String(error)}
        </p>
      </Disclosure>
    </div>
  );
}

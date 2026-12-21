/**
 * Usage by the app that sent the requests: each access key by its name,
 * each key of the settings file by its variable, the page's own Speak and
 * Listen, and requests made without a key. Shown once a key is in use.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import type { UsageApp } from '../../api/admin';
import { count, dollars } from '../../i18n/format';
import { Panel } from '../../ui/Panel';
import { TableScroll } from '../../ui/TableScroll';

export function ByApp({ groups }: { groups: UsageApp[] }) {
  const { t } = useLingui();
  if (!groups.some((group) => group.app != null)) return null;
  const name = (group: UsageApp) =>
    group.source === 'playground' ? t`This page` : (group.app ?? t`Without a key`);
  return (
    <Panel aria-labelledby="by-app" className="gap-4">
      <h2 id="by-app" className="m-0 text-xl">
        <Trans>By app</Trans>
      </h2>
      <TableScroll label={t`Table of use by app`}>
        <table className="w-full border-collapse text-start">
          <thead>
            <tr className="text-sm text-text-2">
              <th scope="col" className="py-2 pe-4 text-start font-semibold">
                <Trans>App</Trans>
              </th>
              <th scope="col" className="py-2 pe-4 text-end font-semibold">
                <Trans>Requests</Trans>
              </th>
              <th scope="col" className="py-2 pe-4 text-end font-semibold">
                <Trans>Failed</Trans>
              </th>
              <th scope="col" className="py-2 text-end font-semibold">
                <Trans>Cost</Trans>
              </th>
            </tr>
          </thead>
          <tbody>
            {groups.map((group) => (
              <tr key={`${group.source}/${group.app ?? ''}`} className="border-t border-border">
                <th scope="row" className="py-2.5 pe-4 text-start font-semibold">
                  {name(group)}
                </th>
                <td className="py-2.5 pe-4 text-end">{count(group.sums.requests)}</td>
                <td className="py-2.5 pe-4 text-end">{count(group.sums.failures)}</td>
                <td className="py-2.5 text-end">{dollars(group.sums.spent_usd)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableScroll>
    </Panel>
  );
}

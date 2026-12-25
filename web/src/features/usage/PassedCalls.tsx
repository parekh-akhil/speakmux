/**
 * The calls apps made to a service's own API (pass-through), by service and
 * app. They are in none of the other sums, and what they cost is not known.
 * Shown once there is one.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import type { Usage } from '../../api/admin';
import { serviceName } from '../../api/names';
import { count } from '../../i18n/format';
import { Panel } from '../../ui/Panel';
import { TableScroll } from '../../ui/TableScroll';

export function PassedCalls({ groups }: { groups: Usage['passed'] }) {
  const { t } = useLingui();
  if (groups.length === 0) return null;
  return (
    <Panel aria-labelledby="passed-calls" className="gap-4">
      <h2 id="passed-calls" className="m-0 text-xl">
        <Trans>Pass-through</Trans>
      </h2>
      <p className="text-text-2">
        <Trans>
          Calls that apps made to a service&apos;s own API. They are not in the sums above, and what
          they cost is not known here: look at the service&apos;s own bill.
        </Trans>
      </p>
      <TableScroll label={t`Table of pass-through calls`}>
        <table className="w-full border-collapse text-start">
          <thead>
            <tr className="text-sm text-text-2">
              <th scope="col" className="py-2 pe-4 text-start font-semibold">
                <Trans>Service</Trans>
              </th>
              <th scope="col" className="py-2 pe-4 text-start font-semibold">
                <Trans>App</Trans>
              </th>
              <th scope="col" className="py-2 pe-4 text-end font-semibold">
                <Trans>Calls</Trans>
              </th>
              <th scope="col" className="py-2 text-end font-semibold">
                <Trans>Failed</Trans>
              </th>
            </tr>
          </thead>
          <tbody>
            {groups.map((group) => (
              <tr key={`${group.service}/${group.app ?? ''}`} className="border-t border-border">
                <th scope="row" className="py-2.5 pe-4 text-start font-semibold">
                  {serviceName(group.service)}
                </th>
                <td className="py-2.5 pe-4">{group.app ?? t`Without a key`}</td>
                <td className="py-2.5 pe-4 text-end">{count(group.calls)}</td>
                <td className="py-2.5 text-end">{count(group.failures)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableScroll>
    </Panel>
  );
}

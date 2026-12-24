/**
 * What OpenAI billed each day, read from its costs API with the admin key
 * of `[billing.openai]`, beside the estimates of the requests the `openai`
 * entries answered. OpenAI counts costs by day in UTC, so a day here is a
 * day in UTC, and its bill cannot be matched to single requests.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import type { OpenAiBilled } from '../../api/admin';
import { count, dollars, shortDay, timeOfDay, utcDay } from '../../i18n/format';
import { Panel } from '../../ui/Panel';
import { TableScroll } from '../../ui/TableScroll';

export function OpenAiBills({ billed }: { billed: OpenAiBilled | null | undefined }) {
  const { t } = useLingui();
  if (!billed) return null;
  const readAt = billed.read_at ?? null;
  return (
    <Panel aria-labelledby="openai-billed" className="gap-4">
      <h2 id="openai-billed" className="m-0 text-xl">
        <Trans>What OpenAI billed</Trans>
      </h2>
      <p className="text-sm text-text-2">
        {billed.one_key ? (
          <Trans>
            OpenAI's own costs, by day in UTC, for the one API key the settings file names. OpenAI
            counts a day for some hours after it ends, so the last day may still grow.
          </Trans>
        ) : (
          <Trans>
            OpenAI's own costs, by day in UTC, for all speech to text of your OpenAI organization,
            including requests that did not go through speakmux. Set api_key_id under
            [billing.openai] to count only the gateway's key.
          </Trans>
        )}
      </p>
      {readAt == null ? (
        <p>
          <Trans>Not read yet. The gateway reads OpenAI's costs every hour.</Trans>
        </p>
      ) : billed.days.length === 0 ? (
        <p>
          <Trans>OpenAI billed nothing for speech to text in this range.</Trans>
        </p>
      ) : (
        <TableScroll label={t`Table of what OpenAI billed by day`}>
          <table className="w-full border-collapse text-start">
            <thead>
              <tr className="text-sm text-text-2">
                <th scope="col" className="py-2 pe-4 text-start font-semibold">
                  <Trans>Day (UTC)</Trans>
                </th>
                <th scope="col" className="py-2 pe-4 text-end font-semibold">
                  <Trans>Requests</Trans>
                </th>
                <th scope="col" className="py-2 pe-4 text-end font-semibold">
                  <Trans>Estimated</Trans>
                </th>
                <th scope="col" className="py-2 text-end font-semibold">
                  <Trans>Billed</Trans>
                </th>
              </tr>
            </thead>
            <tbody>
              {billed.days.map((entry) => (
                <tr key={entry.start} className="border-t border-border">
                  <th scope="row" className="py-2.5 pe-4 text-start font-normal">
                    {utcDay(entry.start)}
                  </th>
                  <td className="py-2.5 pe-4 text-end">{count(entry.requests)}</td>
                  <td className="py-2.5 pe-4 text-end">{dollars(entry.estimated_usd)}</td>
                  <td className="py-2.5 text-end">
                    {entry.billed_usd == null ? t`Not read` : dollars(entry.billed_usd)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </TableScroll>
      )}
      {readAt != null ? (
        <p className="text-sm text-text-2">
          <Trans>
            Last read on {shortDay(readAt)} at {timeOfDay(readAt)}.
          </Trans>
        </p>
      ) : null}
    </Panel>
  );
}

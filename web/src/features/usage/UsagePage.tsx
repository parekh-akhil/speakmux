/**
 * Usage: the speech requests of a range summed up: how many, how many
 * failed, how much audio and text, and an estimated cost, by service, by
 * model and by day, with a CSV of every request.
 */
import { useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { ChartColumn, Download } from 'lucide-react';
import {
  usageCsvHref,
  usageQuery,
  useSignedIn,
  type Usage,
  type UsageGroup,
  type UsageSums,
} from '../../api/admin';
import { serviceName } from '../../api/names';
import { useTitle } from '../../app/useTitle';
import { count, day, dollars, percent, shortDay, took } from '../../i18n/format';
import { CodeBlock } from '../../ui/CodeBlock';
import { Disclosure } from '../../ui/Disclosure';
import { EmptyState } from '../../ui/EmptyState';
import { Notice } from '../../ui/Notice';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { TableScroll } from '../../ui/TableScroll';
import { SegmentedControl } from '../../ui/SegmentedControl';
import { ByApp } from './ByApp';
import { OpenAiBills } from './OpenAiBills';
import { PassedCalls } from './PassedCalls';
import { RupeeRate } from './RupeeRate';
import { LoadState } from '../shared/LoadState';

type Days = '7' | '30' | '90';

export function UsagePage() {
  const { t } = useLingui();
  useTitle(t`Usage`);
  const [days, setDays] = useState<Days>('30');
  const signedIn = useSignedIn();
  const usage = useQuery({ ...usageQuery(Number(days)), enabled: signedIn });
  return (
    <>
      <PageHeader
        area="usage"
        icon={<ChartColumn className="size-7" />}
        title={<Trans>Usage</Trans>}
      >
        <Trans>
          How much each service was used, and what it may have cost. Costs are estimates from each
          service's published prices.
        </Trans>
      </PageHeader>
      <div className="flex flex-wrap items-end justify-between gap-4">
        <SegmentedControl<Days>
          label={t`From the last`}
          showLabel
          value={days}
          onChange={setDays}
          segments={[
            { id: '7', label: t`7 days` },
            { id: '30', label: t`30 days` },
            { id: '90', label: t`90 days` },
          ]}
          className="min-w-72"
        />
        <a
          href={usageCsvHref(Number(days))}
          download
          className="inline-flex min-h-11 items-center gap-2 rounded-full border border-border bg-panel px-5 font-semibold text-text no-underline shadow-panel hover:bg-hover"
        >
          <Download aria-hidden="true" className="size-4" />
          <Trans>Download as CSV</Trans>
        </a>
      </div>
      <LoadState query={usage} rows={3}>
        {(sums) => (
          <>
            <Sums usage={sums} />
            <OpenAiBills billed={sums.openai_billed} />
            <RupeeRate usage={sums} />
          </>
        )}
      </LoadState>
    </>
  );
}

function Sums({ usage }: { usage: Usage }) {
  const { t } = useLingui();
  const { total } = usage;
  if (!usage.enabled && total.requests === 0) {
    return (
      <Notice tone="info" title={<Trans>Requests are not kept</Trans>}>
        <p>
          <Trans>The settings file turns the usage log off. To keep requests, set:</Trans>
        </p>
        <CodeBlock label={t`In config.toml`} code={'[usage]\nenabled = true'} />
      </Notice>
    );
  }
  if (total.requests === 0) {
    return (
      <>
        <EmptyState
          icon={<ChartColumn className="size-8" />}
          title={<Trans>Nothing used yet</Trans>}
        >
          <p>
            <Trans>Once apps or this page send requests, their sums show up here.</Trans>
          </p>
        </EmptyState>
        <PassedCalls groups={usage.passed} />
      </>
    );
  }
  const asOf = usage.prices_as_of ? day(usage.prices_as_of) : null;
  return (
    <>
      <section aria-labelledby="totals-heading" className="grid gap-4 tablet:grid-cols-3">
        <h2 id="totals-heading" className="sr-only">
          <Trans>Totals</Trans>
        </h2>
        <Figure label={t`Requests`} value={count(total.requests)}>
          {total.failures > 0 ? (
            <Trans>{percent(total.failures / total.requests)} failed</Trans>
          ) : (
            <Trans>None failed</Trans>
          )}
        </Figure>
        {total.billed > 0 ? (
          <Figure label={t`Cost`} value={dollars(total.spent_usd)}>
            <BilledShare total={total} />
          </Figure>
        ) : (
          <Figure label={t`Estimated cost`} value={dollars(total.cost_usd)}>
            {asOf ? <Trans>At prices as of {asOf}</Trans> : <Trans>No price was known</Trans>}
          </Figure>
        )}
        <Figure label={t`Typical answer`} value={took(total.mean_latency_ms)}>
          <Trans>The mean time an answer took</Trans>
        </Figure>
      </section>
      {total.unpriced > 0 ? (
        <Notice tone="info">
          <Trans>
            {count(total.unpriced)} answered requests have no cost, because their service publishes
            no price speakmux knows, such as a server of your own.
          </Trans>
        </Notice>
      ) : null}
      {usage.dropped > 0 ? (
        <Notice tone="warn" title={<Trans>Some requests were not kept</Trans>}>
          <Trans>
            {count(usage.dropped)} requests came faster than the gateway could write them down since
            it started, so these sums leave them out.
          </Trans>
        </Notice>
      ) : null}
      <ByService groups={usage.by_service} total={total} />
      <ByModel groups={usage.by_model} />
      <ByApp groups={usage.by_app} />
      <PassedCalls groups={usage.passed} />
      <ByDay usage={usage} />
    </>
  );
}

function Figure({
  label,
  value,
  children,
}: {
  label: string;
  value: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex flex-col gap-1 rounded-panel bg-panel p-5 shadow-panel">
      <p className="text-sm font-semibold text-text-2">{label}</p>
      <p className="font-heading text-3xl font-bold">{value}</p>
      <p className="text-sm text-text-2">{children}</p>
    </div>
  );
}

/**
 * How much of a cost the services billed: the bills they report replace
 * the estimates of those requests, and the rest stays estimated.
 */
function BilledShare({ total }: { total: UsageSums }) {
  const billed = dollars(total.billed_usd);
  const requests = count(total.billed);
  return (
    <Trans>
      {billed} as billed for {requests} requests, the rest estimated
    </Trans>
  );
}

/** What a service is called on the page. */
function groupName(group: UsageGroup, none: string): string {
  return group.service ? serviceName(group.service) : none;
}

/** The audio and text of `sums`, in words. */
function amounts(
  sums: UsageSums,
  minutes: (value: string) => string,
  chars: (value: string) => string,
) {
  const parts: string[] = [];
  if (sums.audio_seconds > 0) {
    parts.push(minutes(count(Math.round((sums.audio_seconds / 60) * 10) / 10)));
  }
  if (sums.characters > 0) parts.push(chars(count(sums.characters)));
  return parts.join(', ');
}

function ByService({ groups, total }: { groups: UsageGroup[]; total: UsageSums }) {
  const { t } = useLingui();
  return (
    <Panel aria-labelledby="by-service" className="gap-4">
      <h2 id="by-service" className="m-0 text-xl">
        <Trans>By service</Trans>
      </h2>
      <ul className="m-0 flex list-none flex-col gap-4 p-0">
        {groups.map((group) => {
          const name = groupName(group, t`No service answered`);
          const share = group.sums.requests / Math.max(1, total.requests);
          const used = amounts(
            group.sums,
            (value) => t`${value} minutes of audio`,
            (value) => t`${value} characters`,
          );
          return (
            <li key={group.service ?? ''} className="flex flex-col gap-1.5">
              <div className="flex flex-wrap items-baseline justify-between gap-2">
                <p className="font-semibold">{name}</p>
                <p className="text-sm">
                  {group.service ? (
                    <Trans>
                      {count(group.sums.requests)} requests, {dollars(group.sums.spent_usd)}
                    </Trans>
                  ) : (
                    <Trans>{count(group.sums.requests)} requests</Trans>
                  )}
                </p>
              </div>
              <div
                aria-hidden="true"
                className="area-usage h-2.5 overflow-hidden rounded-full bg-subtle"
              >
                <div
                  className="h-full rounded-full bg-(--area)"
                  style={{ width: `${Math.max(2, Math.round(share * 100))}%` }}
                />
              </div>
              <p className="text-sm text-text-2">
                {percent(share)}
                {used ? ` · ${used}` : null}
                {group.sums.failures > 0 ? ` · ${t`${count(group.sums.failures)} failed`}` : null}
              </p>
            </li>
          );
        })}
      </ul>
    </Panel>
  );
}

function ByModel({ groups }: { groups: UsageGroup[] }) {
  const { t } = useLingui();
  if (groups.length === 0) return null;
  return (
    <Panel aria-labelledby="by-model" className="gap-4">
      <h2 id="by-model" className="m-0 text-xl">
        <Trans>By model</Trans>
      </h2>
      <TableScroll label={t`Table of use by model`}>
        <table className="w-full border-collapse text-start">
          <thead>
            <tr className="text-sm text-text-2">
              <th scope="col" className="py-2 pe-4 text-start font-semibold">
                <Trans>Model</Trans>
              </th>
              <th scope="col" className="py-2 pe-4 text-end font-semibold">
                <Trans>Requests</Trans>
              </th>
              <th scope="col" className="py-2 pe-4 text-end font-semibold">
                <Trans>Used</Trans>
              </th>
              <th scope="col" className="py-2 text-end font-semibold">
                <Trans>Cost</Trans>
              </th>
            </tr>
          </thead>
          <tbody>
            {groups.map((group) => (
              <tr
                key={`${group.service ?? ''}/${group.model ?? ''}/${group.side ?? ''}`}
                className="border-t border-border"
              >
                <th scope="row" className="py-2.5 pe-4 text-start font-normal">
                  <span className="font-semibold">{groupName(group, '')}</span>{' '}
                  <code className="text-sm">{group.model}</code>
                </th>
                <td className="py-2.5 pe-4 text-end">{count(group.sums.requests)}</td>
                <td className="py-2.5 pe-4 text-end text-sm">
                  {amounts(
                    group.sums,
                    (value) => t`${value} min`,
                    (value) => t`${value} chars`,
                  )}
                </td>
                <td className="py-2.5 text-end">
                  {group.sums.unpriced === group.sums.requests - group.sums.failures &&
                  group.sums.unpriced > 0
                    ? t`No price`
                    : dollars(group.sums.spent_usd)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableScroll>
    </Panel>
  );
}

function ByDay({ usage }: { usage: Usage }) {
  const { t } = useLingui();
  const days = usage.by_day;
  const most = Math.max(1, ...days.map((entry) => entry.sums.requests));
  const width = 640;
  const height = 160;
  const slot = width / Math.max(days.length, 1);
  const bar = Math.max(4, Math.min(28, slot * 0.6));
  return (
    <Panel aria-labelledby="by-day" className="area-usage gap-4">
      <h2 id="by-day" className="m-0 text-xl">
        <Trans>By day</Trans>
      </h2>
      <svg
        viewBox={`0 0 ${width} ${height + 24}`}
        role="img"
        aria-label={t`Requests on each day with requests; the table below has the numbers.`}
        className="h-auto w-full"
      >
        {days.map((entry, index) => {
          const tall = (entry.sums.requests / most) * height;
          const failed = (entry.sums.failures / most) * height;
          const x = index * slot + (slot - bar) / 2;
          return (
            <g key={entry.start}>
              <rect
                x={x}
                y={height - tall}
                width={bar}
                height={tall}
                rx={4}
                className="fill-(--area)"
              />
              {failed > 0 ? (
                <rect
                  x={x}
                  y={height - failed}
                  width={bar}
                  height={failed}
                  rx={4}
                  className="fill-(--sm-bad)"
                />
              ) : null}
              {days.length <= 14 ? (
                <text
                  x={x + bar / 2}
                  y={height + 18}
                  textAnchor="middle"
                  className="fill-(--sm-text-2) text-[12px]"
                >
                  {shortDay(entry.start)}
                </text>
              ) : null}
            </g>
          );
        })}
      </svg>
      <p className="flex flex-wrap gap-4 text-sm text-text-2">
        <span className="flex items-center gap-1.5">
          <span aria-hidden="true" className="inline-block size-3 rounded-sm bg-(--area)" />
          <Trans>Requests</Trans>
        </span>
        <span className="flex items-center gap-1.5">
          <span aria-hidden="true" className="inline-block size-3 rounded-sm bg-(--sm-bad)" />
          <Trans>Of them failed</Trans>
        </span>
      </p>
      <Disclosure title={<Trans>Show as table</Trans>}>
        <table className="w-full border-collapse">
          <thead>
            <tr className="text-sm text-text-2">
              <th scope="col" className="py-2 pe-4 text-start font-semibold">
                <Trans>Day</Trans>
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
            {days.map((entry) => (
              <tr key={entry.start} className="border-t border-border">
                <th scope="row" className="py-2 pe-4 text-start font-normal">
                  {shortDay(entry.start)}
                </th>
                <td className="py-2 pe-4 text-end">{count(entry.sums.requests)}</td>
                <td className="py-2 pe-4 text-end">{count(entry.sums.failures)}</td>
                <td className="py-2 text-end">{dollars(entry.sums.spent_usd)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Disclosure>
    </Panel>
  );
}

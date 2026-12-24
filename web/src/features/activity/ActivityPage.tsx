/**
 * Activity: the speech requests the gateway kept, the newest first, with
 * which service answered, how long it took and its estimated cost. One
 * request opens with every service that was tried.
 */
import { useState } from 'react';
import type { MessageDescriptor } from '@lingui/core';
import { msg } from '@lingui/core/macro';
import { Trans, useLingui } from '@lingui/react/macro';
import { useInfiniteQuery, useQuery } from '@tanstack/react-query';
import { CircleCheck, CircleX, History, LogOut, Mic, Volume2 } from 'lucide-react';
import {
  accessKeysQuery,
  activityDetailQuery,
  activityQuery,
  useSignedIn,
  type ActivityFilters,
  type ActivityItem,
} from '../../api/admin';
import { serviceName, splitTarget } from '../../api/names';
import { useTitle } from '../../app/useTitle';
import { dollars, moment, rupees, seconds, took } from '../../i18n/format';
import { Badge } from '../../ui/Badge';
import { Button } from '../../ui/Button';
import { CodeBlock } from '../../ui/CodeBlock';
import { Dialog } from '../../ui/Dialog';
import { EmptyState } from '../../ui/EmptyState';
import { Notice } from '../../ui/Notice';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { SegmentedControl } from '../../ui/SegmentedControl';
import { Select } from '../../ui/Select';
import { Skeleton } from '../../ui/Skeleton';
import { reason } from '../shared/explain';

const DAY = 86_400;

type Range = '1' | '7' | '30';
type Side = 'all' | 'stt' | 'tts';
type Outcome = 'all' | 'ok' | 'failed';

/** The choice of the app filter that lets every app through. */
const ALL_APPS = '\u0000all';

/** The name Activity gives a key of the settings file: its variable. */
function variableOf(reference: string): string {
  return reference.replace(/^(env|secret):/, '');
}

export function ActivityPage() {
  const { t } = useLingui();
  useTitle(t`Activity`);
  const [range, setRange] = useState<Range>('1');
  const [side, setSide] = useState<Side>('all');
  const [outcome, setOutcome] = useState<Outcome>('all');
  const [app, setApp] = useState<string>(ALL_APPS);
  const [open, setOpen] = useState<number | null>(null);
  const filters: ActivityFilters = {
    range: Number(range) * DAY,
    side: side === 'all' ? null : side,
    outcome: outcome === 'all' ? null : outcome,
    app: app === ALL_APPS ? null : app,
  };
  const signedIn = useSignedIn();
  const keys = useQuery({ ...accessKeysQuery, enabled: signedIn });
  const apps = [
    ...(keys.data?.keys.map((key) => key.name) ?? []),
    ...(keys.data?.file_keys.map(variableOf) ?? []),
  ];
  const pages = useInfiniteQuery({ ...activityQuery(filters), enabled: signedIn });
  const items = pages.data?.pages.flatMap((page) => page.items) ?? [];
  const enabled = pages.data?.pages[0]?.enabled ?? true;
  return (
    <>
      <PageHeader
        area="activity"
        icon={<History className="size-7" />}
        title={<Trans>Activity</Trans>}
      >
        <Trans>
          Each request apps and this page sent, which service answered and what it cost. The text
          and the audio are never kept.
        </Trans>
      </PageHeader>
      <Panel aria-label={t`Which requests`} className="gap-4">
        <div className="grid gap-4 desktop:grid-cols-3">
          <SegmentedControl<Range>
            label={t`From the last`}
            showLabel
            value={range}
            onChange={setRange}
            segments={[
              { id: '1', label: t`24 hours` },
              { id: '7', label: t`7 days` },
              { id: '30', label: t`30 days` },
            ]}
          />
          <SegmentedControl<Side>
            label={t`Which way`}
            showLabel
            value={side}
            onChange={setSide}
            segments={[
              { id: 'all', label: t`Both` },
              { id: 'stt', label: t`Listen` },
              { id: 'tts', label: t`Speak` },
            ]}
          />
          <SegmentedControl<Outcome>
            label={t`Result`}
            showLabel
            value={outcome}
            onChange={setOutcome}
            segments={[
              { id: 'all', label: t`All` },
              { id: 'ok', label: t`Answered` },
              { id: 'failed', label: t`Failed` },
            ]}
          />
        </div>
        {apps.length > 0 ? (
          <Select
            label={t`App`}
            className="max-w-sm"
            value={app}
            onChange={setApp}
            options={[
              { id: ALL_APPS, label: t`Every app` },
              ...apps.map((name) => ({ id: name, label: name })),
            ]}
          />
        ) : null}
      </Panel>
      {!enabled ? (
        <Notice tone="info" title={<Trans>Requests are not kept</Trans>}>
          <p>
            <Trans>The settings file turns the usage log off. To keep requests, set:</Trans>
          </p>
          <CodeBlock label={t`In config.toml`} code={'[usage]\nenabled = true'} />
        </Notice>
      ) : null}
      {pages.isError ? (
        <Notice
          tone="bad"
          title={<Trans>Activity could not be loaded</Trans>}
          action={
            <Button variant="secondary" onPress={() => void pages.refetch()}>
              <Trans>Try again</Trans>
            </Button>
          }
        >
          <Trans>The gateway did not answer as expected. Check that it is running.</Trans>
        </Notice>
      ) : pages.data === undefined ? (
        <div aria-busy="true" className="grid gap-3">
          {[0, 1, 2, 3].map((row) => (
            <Skeleton key={row} className="h-16 w-full rounded-2xl" />
          ))}
        </div>
      ) : items.length === 0 ? (
        enabled ? (
          <EmptyState
            icon={<History className="size-8" />}
            title={<Trans>No requests here yet</Trans>}
          >
            <p>
              <Trans>
                Requests show up here a moment after they end. Try Speak or Listen, or widen the
                range.
              </Trans>
            </p>
          </EmptyState>
        ) : null
      ) : (
        <section aria-labelledby="requests-heading" className="flex flex-col gap-3">
          <h2 id="requests-heading" className="sr-only">
            <Trans>Requests</Trans>
          </h2>
          <ol className="m-0 flex list-none flex-col gap-2 p-0">
            {items.map((item) => (
              <li key={item.id}>
                <Row item={item} onOpen={() => setOpen(item.id)} />
              </li>
            ))}
          </ol>
          {pages.hasNextPage ? (
            <Button
              variant="secondary"
              className="self-center"
              isDisabled={pages.isFetchingNextPage}
              onPress={() => void pages.fetchNextPage()}
            >
              {pages.isFetchingNextPage ? <Trans>Loading more…</Trans> : <Trans>Show more</Trans>}
            </Button>
          ) : null}
        </section>
      )}
      <Dialog
        title={<Trans>One request</Trans>}
        isOpen={open !== null}
        onOpenChange={(isOpen) => {
          if (!isOpen) setOpen(null);
        }}
      >
        {(close) =>
          open === null ? null : (
            <>
              <Detail id={open} />
              <Button variant="secondary" className="self-end" onPress={close}>
                <Trans>Close</Trans>
              </Button>
            </>
          )
        }
      </Dialog>
    </>
  );
}

/** What a request asked for, in words. */
function asked(item: ActivityItem): string {
  return item.route ?? item.model;
}

function Row({ item, onOpen }: { item: ActivityItem; onOpen: () => void }) {
  const { t } = useLingui();
  const ok = item.outcome === 'ok';
  const left = item.outcome === 'client_closed';
  const answered = item.service ? serviceName(item.service) : null;
  const when = moment(item.at);
  const what = asked(item);
  const billed = item.billed_usd != null ? dollars(item.billed_usd) : null;
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-2xl bg-panel px-4 py-3 shadow-panel">
      <span
        aria-hidden="true"
        className={`grid size-10 shrink-0 place-items-center rounded-xl ${
          item.side === 'tts' ? 'area-speak' : 'area-listen'
        } bg-(--area-soft) text-(--area-ink)`}
      >
        {item.side === 'tts' ? <Volume2 className="size-5" /> : <Mic className="size-5" />}
      </span>
      <div className="flex min-w-0 flex-1 basis-52 flex-col">
        <p className="truncate font-semibold">
          <span className="sr-only">{item.side === 'tts' ? t`Speak:` : t`Listen:`} </span>
          {what}
        </p>
        <p className="text-sm text-text-2">
          {when}
          {item.source === 'playground' ? (
            <>
              {' · '}
              {t`from this page`}
            </>
          ) : item.app ? (
            <>
              {' · '}
              {t`from ${item.app}`}
            </>
          ) : null}
        </p>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        {ok ? (
          <Badge tone="ok">
            <CircleCheck aria-hidden="true" className="size-3.5" />
            {answered ? t`${answered} answered` : t`Answered`}
          </Badge>
        ) : left ? (
          <Badge>
            <LogOut aria-hidden="true" className="size-3.5" />
            <Trans>Stopped early</Trans>
          </Badge>
        ) : (
          <Badge tone="bad">
            <CircleX aria-hidden="true" className="size-3.5" />
            <Trans>Failed</Trans>
          </Badge>
        )}
        {item.streamed ? (
          <Badge tone="info">
            <Trans>Streamed</Trans>
          </Badge>
        ) : null}
        {item.live ? (
          <Badge tone="info">
            <Trans>Live</Trans>
          </Badge>
        ) : null}
        <span className="text-sm text-text-2">{took(item.latency_ms)}</span>
        {billed !== null ? (
          <span className="text-sm font-semibold">{t`${billed} billed`}</span>
        ) : item.cost_usd != null ? (
          <span className="text-sm font-semibold">{dollars(item.cost_usd)}</span>
        ) : null}
      </div>
      <Button variant="secondary" onPress={onOpen} aria-label={t`Details of ${what}, ${when}`}>
        <Trans>Details</Trans>
      </Button>
    </div>
  );
}

function Detail({ id }: { id: number }) {
  const { t, i18n } = useLingui();
  const signedIn = useSignedIn();
  const detail = useQuery({ ...activityDetailQuery(id), enabled: signedIn });
  if (detail.isError) {
    return (
      <Notice tone="bad">
        <Trans>This request is no longer kept.</Trans>
      </Notice>
    );
  }
  if (detail.data === undefined) {
    return <Skeleton className="h-40 w-full rounded-2xl" />;
  }
  const { request, attempts } = detail.data;
  const failure = i18n._(reason(request.outcome));
  const facts: [string, string][] = [
    [t`When`, moment(request.at)],
    [t`Asked for`, asked(request)],
    [
      t`From`,
      request.source === 'playground' ? t`This page` : (request.app ?? t`An app, without a key`),
    ],
    [t`Took`, took(request.latency_ms)],
  ];
  if (request.streamed) {
    if (request.first_ms != null) facts.push([t`First sound`, took(request.first_ms)]);
    facts.push([
      t`Sent`,
      request.streamed === 'provider' ? t`While it was made` : t`In finished pieces`,
    ]);
  }
  if (request.live) {
    facts.push([t`Kind`, t`Live, while someone spoke`]);
    if (request.first_ms != null) facts.push([t`First words`, took(request.first_ms)]);
  }
  if (request.audio_seconds != null) facts.push([t`Audio`, seconds(request.audio_seconds)]);
  if (request.characters != null) facts.push([t`Characters`, String(request.characters)]);
  if (request.language) facts.push([t`Language`, request.language]);
  facts.push([
    t`Estimated cost`,
    request.cost_usd != null
      ? dollars(request.cost_usd)
      : request.outcome === 'ok' || request.outcome === 'client_closed'
        ? t`No price known`
        : t`Nothing, it failed`,
  ]);
  if (request.cost_usd != null) {
    const basis = estimatedFrom(request.cost_basis ?? null);
    if (basis !== null) facts.push([t`Estimated from`, i18n._(basis)]);
    if (request.price_from === 'settings') facts.push([t`Price`, t`Your own, from [prices]`]);
    if (request.inr_per_usd != null) {
      const rate = rupees(request.inr_per_usd);
      facts.push([t`Converted`, t`From rupees, at ${rate} a dollar`]);
    }
  }
  const service = request.service ? serviceName(request.service) : '';
  if (request.billed === 'billed' && request.billed_usd != null) {
    const amount = dollars(request.billed_usd);
    facts.push([t`Billed`, t`${amount}, as ${service} reports it`]);
  } else if (request.billed === 'waiting') {
    facts.push([t`Billed`, t`Not read yet: ${service} reports a bill a few minutes later`]);
  } else if (request.billed === 'unknown') {
    facts.push([t`Billed`, t`Not known: ${service} did not report it to this key`]);
  }
  return (
    <div className="flex flex-col gap-4">
      <p>
        {request.outcome === 'ok' ? (
          <Trans>It was answered.</Trans>
        ) : request.outcome === 'client_closed' ? (
          <Trans>The app stopped listening before the end.</Trans>
        ) : (
          <Trans>It failed: {failure}.</Trans>
        )}
      </p>
      <dl className="m-0 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5">
        {facts.map(([name, value]) => (
          <div key={name} className="contents">
            <dt className="text-text-2">{name}</dt>
            <dd className="m-0 break-all font-semibold">{value}</dd>
          </div>
        ))}
      </dl>
      {attempts.length > 0 ? (
        <section aria-labelledby="tried-heading" className="flex flex-col gap-2">
          <h3 id="tried-heading" className="m-0 text-base">
            <Trans>Services tried, in order</Trans>
          </h3>
          <ol className="m-0 flex list-none flex-col gap-1.5 p-0">
            {attempts.map((attempt, index) => {
              const { entry, model } = splitTarget(attempt.target);
              const service = serviceName(entry);
              const time = took(attempt.latency_ms);
              const why = i18n._(reason(attempt.outcome));
              return (
                <li key={index} className="flex items-start gap-2.5">
                  {attempt.outcome === 'ok' ? (
                    <CircleCheck aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-ok" />
                  ) : (
                    <CircleX aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-bad" />
                  )}
                  <span>
                    {attempt.outcome === 'ok'
                      ? t`${service} answered with ${model}, in ${time}.`
                      : t`${service} could not answer with ${model}: ${why}.`}
                  </span>
                </li>
              );
            })}
          </ol>
        </section>
      ) : null}
    </div>
  );
}

/** How a cost was estimated, in words, or null when it was not said. */
function estimatedFrom(basis: string | null): MessageDescriptor | null {
  switch (basis) {
    case 'length':
      return msg`The length of the audio or text`;
    case 'tokens':
      return msg`The tokens the service counted`;
    case 'tokens_from_length':
      return msg`Tokens worked out from the length`;
    default:
      return null;
  }
}

/**
 * Home: whether the gateway runs and whether anything needs a look, the
 * setup steps still left, today's numbers, the way to try it, and how to
 * connect an app.
 */
import { useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { Link } from '@tanstack/react-router';
import { ArrowRight, CircleCheck, Circle, House, Mic, Volume2 } from 'lucide-react';
import {
  healthQuery,
  problemsQuery,
  statusQuery,
  todayQuery,
  type Status,
  useSignedIn,
} from '../../api/admin';
import { count, dollars, percent } from '../../i18n/format';
import { useHealth } from '../../api/queries';
import { useTitle } from '../../app/useTitle';
import { PageHeader } from '../../ui/PageHeader';
import { Notice } from '../../ui/Notice';
import { Panel } from '../../ui/Panel';
import { cn } from '../../ui/cn';
import { ConnectApp } from './ConnectApp';

export function HomePage() {
  const { t } = useLingui();
  useTitle(t`Home`);
  const health = useHealth();
  const signedIn = useSignedIn();
  const status = useQuery({ ...statusQuery, enabled: signedIn });
  const answered = useFirstAnswers();
  const keyed = status.data?.authentication ?? true;
  const title =
    health.data === false ? (
      <Trans>Your speech gateway is not answering</Trans>
    ) : (
      <Trans>Your speech gateway is running</Trans>
    );
  return (
    <>
      <PageHeader area="home" icon={<House className="size-7" />} title={title}>
        {health.data === false ? (
          <Trans>Start it again with speakmux start, then reload this page.</Trans>
        ) : (
          <Trans>
            Apps can send it text to speak and recordings to write down. Try it here first.
          </Trans>
        )}
      </PageHeader>

      {answered ? (
        <>
          {health.data === false ? null : <NeedsALook />}
          {status.data ? <Checklist status={status.data} /> : null}
          <Today />

          <div className="grid gap-6 tablet:grid-cols-2">
            <TryCard
              area="speak"
              to="/speak"
              icon={<Volume2 className="size-6" />}
              title={<Trans>Turn text into speech</Trans>}
              action={<Trans>Open Speak</Trans>}
            >
              <Trans>Type a sentence, pick a voice and hear it in a few seconds.</Trans>
            </TryCard>
            <TryCard
              area="listen"
              to="/listen"
              icon={<Mic className="size-6" />}
              title={<Trans>Turn speech into text</Trans>}
              action={<Trans>Open Listen</Trans>}
            >
              <Trans>Record yourself or drop in a recording, and get the words back.</Trans>
            </TryCard>
          </div>

          <ConnectApp keyed={keyed} />
        </>
      ) : null}
    </>
  );
}

/**
 * Whether the first answers for this page are in. Each may put a panel above
 * the others, so the page waits for all of them and is drawn once: drawn one
 * by one, what is already there would jump. An answer that fails is not
 * waited for again, and once drawn the page stays, also while something is
 * asked again.
 */
function useFirstAnswers(): boolean {
  const enabled = useSignedIn();
  const [drawn, setDrawn] = useState(false);
  const answers = [
    useQuery({ ...statusQuery, enabled }),
    useQuery({ ...problemsQuery, enabled }),
    useQuery({ ...healthQuery, enabled }),
    useQuery({ ...todayQuery, enabled }),
  ];
  const waiting = answers.filter((answer) => answer.isLoading && answer.failureCount === 0);
  if (enabled && waiting.length === 0 && !drawn) setDrawn(true);
  return drawn || waiting.length === 0;
}

/** One line when the file or a service needs attention, and nothing otherwise. */
function NeedsALook() {
  const signedIn = useSignedIn();
  const problems = useQuery({ ...problemsQuery, enabled: signedIn });
  const health = useQuery({ ...healthQuery, enabled: signedIn });
  const found = problems.data;
  const resting =
    health.data?.routes.reduce(
      (sum, route) => sum + route.targets.filter((target) => target.state === 'resting').length,
      0,
    ) ?? 0;
  const fileTrouble = found ? found.problems.length + found.unset.length : 0;
  if (fileTrouble === 0 && resting === 0) return null;
  return (
    <Notice
      tone="warn"
      title={<Trans>Something needs a look</Trans>}
      action={
        <Link
          to="/health-check"
          className="inline-flex min-h-11 shrink-0 items-center gap-2 font-semibold text-link no-underline hover:text-link-strong"
        >
          <Trans>Open Health check</Trans>
          <ArrowRight aria-hidden="true" className="size-4" />
        </Link>
      }
    >
      {fileTrouble > 0 && resting > 0 ? (
        <Trans>The settings file has problems, and some services are resting.</Trans>
      ) : fileTrouble > 0 ? (
        <Trans>The settings file has problems.</Trans>
      ) : (
        <Trans>Some services are resting after failing.</Trans>
      )}
    </Notice>
  );
}

/** Today's requests, failures and cost, once there is a request today. */
function Today() {
  const signedIn = useSignedIn();
  const today = useQuery({ ...todayQuery, enabled: signedIn });
  const total = today.data?.total;
  if (!total || total.requests === 0) return null;
  return (
    <Panel aria-labelledby="today" className="area-usage">
      <div className="flex flex-wrap items-baseline justify-between gap-3">
        <h2 id="today" className="m-0 text-xl">
          <Trans>Today</Trans>
        </h2>
        <Link
          to="/usage"
          className="inline-flex min-h-11 items-center gap-2 font-semibold text-link no-underline hover:text-link-strong"
        >
          <Trans>Open Usage</Trans>
          <ArrowRight aria-hidden="true" className="size-4" />
        </Link>
      </div>
      <dl className="m-0 grid grid-cols-3 gap-4">
        <div className="flex flex-col">
          <dt className="text-sm text-text-2">
            <Trans>Requests</Trans>
          </dt>
          <dd className="m-0 font-heading text-2xl font-bold">{count(total.requests)}</dd>
        </div>
        <div className="flex flex-col">
          <dt className="text-sm text-text-2">
            <Trans>Failed</Trans>
          </dt>
          <dd className="m-0 font-heading text-2xl font-bold">
            {percent(total.failures / total.requests)}
          </dd>
        </div>
        <div className="flex flex-col">
          <dt className="text-sm text-text-2">
            {total.billed > 0 ? <Trans>Cost</Trans> : <Trans>Estimated cost</Trans>}
          </dt>
          <dd className="m-0 font-heading text-2xl font-bold">{dollars(total.spent_usd)}</dd>
        </div>
      </dl>
    </Panel>
  );
}

/** The setup steps, while any is left. */
function Checklist({ status }: { status: Status }) {
  const left = status.checklist.filter((step) => !step.done).length;
  if (left === 0) return null;
  return (
    <Panel aria-labelledby="setup-steps">
      <h2 id="setup-steps" className="m-0 text-xl">
        <Trans>Finish setting up</Trans>
      </h2>
      <ol className="m-0 flex list-none flex-col gap-3 p-0">
        {status.checklist.map((step) => (
          <li key={step.id} className="flex items-start gap-3">
            {step.done ? (
              <CircleCheck aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-ok" />
            ) : (
              <Circle aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-text-2" />
            )}
            <div className="flex flex-col gap-0.5">
              <p className={cn('font-semibold', step.done && 'text-text-2 line-through')}>
                <StepTitle id={step.id} />
                <span className="sr-only">
                  {step.done ? <Trans>(done)</Trans> : <Trans>(not done yet)</Trans>}
                </span>
              </p>
              {step.done ? null : <StepHelp id={step.id} />}
            </div>
          </li>
        ))}
      </ol>
    </Panel>
  );
}

function StepTitle({ id }: { id: string }) {
  switch (id) {
    case 'add_service':
      return <Trans>Add a speech service</Trans>;
    case 'add_route':
      return <Trans>Add a route with a fallback</Trans>;
    default:
      return <Trans>Protect the gateway with a key</Trans>;
  }
}

function StepHelp({ id }: { id: string }) {
  const link =
    'inline-flex items-center gap-1 font-semibold text-link no-underline hover:text-link-strong';
  switch (id) {
    case 'add_service':
      return (
        <p className="text-sm text-text-2">
          <Trans>A service is a provider such as Groq, with your key for it.</Trans>{' '}
          <Link to="/services" className={link}>
            <Trans>See how</Trans>
          </Link>
        </p>
      );
    case 'add_route':
      return (
        <p className="text-sm text-text-2">
          <Trans>A route tries a second service when the first one fails.</Trans>{' '}
          <Link to="/routes" className={link}>
            <Trans>See how</Trans>
          </Link>
        </p>
      );
    default:
      return (
        <p className="text-sm text-text-2">
          <Trans>Make a key for each app and require one, so only your apps can use it.</Trans>{' '}
          <Link to="/access-keys" className={link}>
            <Trans>Open Access keys</Trans>
          </Link>
        </p>
      );
  }
}

function TryCard({
  area,
  to,
  icon,
  title,
  action,
  children,
}: {
  area: 'speak' | 'listen';
  to: '/speak' | '/listen';
  icon: React.ReactNode;
  title: React.ReactNode;
  action: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <Panel
      className={cn(
        `area-${area}`,
        'transition-[transform,box-shadow] duration-300 ease-sm hover:-translate-y-1 hover:shadow-raised',
      )}
    >
      <span
        aria-hidden="true"
        className="grid size-12 place-items-center rounded-2xl bg-(--area-soft) text-(--area-ink)"
      >
        {icon}
      </span>
      <h2 className="m-0 text-xl">{title}</h2>
      <p className="text-text-2">{children}</p>
      <Link
        to={to}
        className="inline-flex min-h-11 items-center gap-2 self-start font-semibold text-link no-underline hover:text-link-strong"
      >
        {action}
        <ArrowRight aria-hidden="true" className="size-4" />
      </Link>
    </Panel>
  );
}

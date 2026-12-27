/**
 * Health check: what is wrong with the settings file, what may be wrong,
 * which keys are not set, which services rest after failing, the owner's own
 * monitoring, and the usage counts for the project. Refreshes on its own while the page is open.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { CircleCheck, HeartPulse } from 'lucide-react';
import {
  healthQuery,
  metricsQuery,
  problemsQuery,
  telemetryQuery,
  type Health,
  type Problems,
  type TargetHealth,
  useSignedIn,
} from '../../api/admin';
import { useTitle } from '../../app/useTitle';
import { fromNow, timeOfDay } from '../../i18n/format';
import { Badge } from '../../ui/Badge';
import { Button } from '../../ui/Button';
import { Notice } from '../../ui/Notice';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { ServiceBadge } from '../../ui/ServiceBadge';
import { Refused, type Settings, useSettings } from '../settings/useSettings';
import { LoadState } from '../shared/LoadState';
import { Monitoring } from './Monitoring';
import { UsageCounts } from './UsageCounts';
import { problemFix, restCause, warningFix } from './fixes';

export function HealthPage() {
  const { t } = useLingui();
  useTitle(t`Health check`);
  const signedIn = useSignedIn();
  const problems = useQuery({ ...problemsQuery, enabled: signedIn });
  const health = useQuery({ ...healthQuery, enabled: signedIn });
  const metrics = useQuery({ ...metricsQuery, enabled: signedIn });
  const telemetry = useQuery({ ...telemetryQuery, enabled: signedIn });
  const settings = useSettings();
  return (
    <>
      <PageHeader
        area="health"
        icon={<HeartPulse className="size-7" />}
        title={<Trans>Health check</Trans>}
      >
        <Trans>
          Whether the settings file is sound, and whether each service answers. This page keeps
          itself up to date.
        </Trans>
      </PageHeader>
      <LoadState query={problems} rows={1}>
        {(found) => <FileCheck found={found} settings={settings} />}
      </LoadState>
      <LoadState query={health} rows={2}>
        {(read) => <Resting health={read} />}
      </LoadState>
      <LoadState query={metrics} rows={1}>
        {(read) => <Monitoring metrics={read} />}
      </LoadState>
      {telemetry.data && telemetry.data.held !== 'no_address' ? (
        <UsageCounts telemetry={telemetry.data} />
      ) : null}
    </>
  );
}

function FileCheck({ found, settings }: { found: Problems; settings: Settings }) {
  const clean =
    found.problems.length === 0 && found.warnings.length === 0 && found.unset.length === 0;
  return (
    <Panel aria-labelledby="file-check" className="gap-4">
      <h2 id="file-check" className="m-0 text-xl">
        <Trans>Settings file</Trans>
      </h2>
      <p className="break-all text-sm text-text-2">
        <code>{found.file}</code>
      </p>
      {found.changed ? (
        <Notice
          tone="info"
          title={<Trans>The file changed since the gateway read it</Trans>}
          action={
            settings.canChange && found.problems.length === 0 ? (
              <Button isDisabled={settings.busy} onPress={() => void settings.reload()}>
                <Trans>Reload from file</Trans>
              </Button>
            ) : undefined
          }
        >
          {settings.canChange ? (
            <Trans>
              What you see here is the file as it is now. Reload it to use it; a file with problems
              is not used.
            </Trans>
          ) : (
            <Trans>
              What you see here is the file as it is now. Start the gateway again to use it.
            </Trans>
          )}
        </Notice>
      ) : null}
      <Refused settings={settings} />
      {settings.outcome?.kind === 'reloaded' ? (
        <Notice tone="ok" title={<Trans>Reloaded from the file</Trans>}>
          <Trans>The next request uses it.</Trans>
        </Notice>
      ) : null}
      {clean ? (
        <p className="flex items-center gap-2 font-semibold text-ok">
          <CircleCheck aria-hidden="true" className="size-5" />
          <Trans>No problems found.</Trans>
        </p>
      ) : null}
      {found.problems.length > 0 ? (
        <section aria-labelledby="file-problems" className="flex flex-col gap-3">
          <h3 id="file-problems" className="m-0 text-base">
            <Trans>Problems the gateway would not start with</Trans>
          </h3>
          <ul className="m-0 flex list-none flex-col gap-3 p-0">
            {found.problems.map((problem, index) => (
              <li key={index}>
                <Notice
                  tone="bad"
                  title={
                    problem.line != null ? (
                      <Trans>
                        Line {problem.line}, column {problem.column ?? 1}
                      </Trans>
                    ) : (
                      <Trans>In the file</Trans>
                    )
                  }
                >
                  <p>{problemFix(problem.code) ?? problem.message}</p>
                  {problemFix(problem.code) ? (
                    <p className="text-sm text-text-2">{problem.message}</p>
                  ) : null}
                </Notice>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      {found.unset.length > 0 ? (
        <section aria-labelledby="file-unset" className="flex flex-col gap-2">
          <h3 id="file-unset" className="m-0 text-base">
            <Trans>Keys that are not set</Trans>
          </h3>
          <p className="text-sm text-text-2">
            <Trans>
              The file names these environment variables, and the gateway does not have them.
            </Trans>
          </p>
          <ul className="m-0 flex list-none flex-wrap gap-2 p-0">
            {found.unset.map((name) => (
              <li key={name}>
                <Badge tone="warn">
                  <code>{name}</code>
                </Badge>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      {found.warnings.length > 0 ? (
        <section aria-labelledby="file-warnings" className="flex flex-col gap-3">
          <h3 id="file-warnings" className="m-0 text-base">
            <Trans>Worth a look</Trans>
          </h3>
          <ul className="m-0 flex list-none flex-col gap-3 p-0">
            {found.warnings.map((warning, index) => (
              <li key={index}>
                <Notice tone="warn" title={<Trans>Route {warning.route}</Trans>}>
                  <p>{warningFix(warning.code) ?? warning.message}</p>
                  {warningFix(warning.code) ? (
                    <p className="text-sm text-text-2">{warning.message}</p>
                  ) : null}
                </Notice>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </Panel>
  );
}

function Resting({ health }: { health: Health }) {
  const resting = health.routes.flatMap((route) =>
    route.targets
      .filter((target) => target.state === 'resting')
      .map((target) => ({ route: route.name, target })),
  );
  const total = health.routes.reduce((sum, route) => sum + route.targets.length, 0);
  return (
    <Panel aria-labelledby="services-health" className="gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 id="services-health" className="m-0 text-xl">
          <Trans>Services</Trans>
        </h2>
        <p className="text-sm text-text-2">
          <Trans>Checked at {timeOfDay(health.read_at)}</Trans>
        </p>
      </div>
      {resting.length === 0 ? (
        <p className="flex items-center gap-2 font-semibold text-ok">
          <CircleCheck aria-hidden="true" className="size-5" />
          {total === 0 ? (
            <Trans>Nothing to check yet.</Trans>
          ) : (
            <Trans>Every service is available.</Trans>
          )}
        </p>
      ) : (
        <>
          <p>
            <Trans>
              The gateway skips a service that keeps failing for a while, and tries the next one.
            </Trans>
          </p>
          <ul className="m-0 flex list-none flex-col gap-3 p-0">
            {resting.map(({ route, target }) => (
              <li key={`${route}/${target.service}/${target.model}/${target.key}`}>
                <RestingTarget route={route} target={target} now={health.read_at} />
              </li>
            ))}
          </ul>
        </>
      )}
    </Panel>
  );
}

function RestingTarget({
  route,
  target,
  now,
}: {
  route: string;
  target: TargetHealth;
  now: number;
}) {
  return (
    <div className="flex items-start gap-3 rounded-2xl bg-subtle p-3">
      <ServiceBadge entry={target.service} size="small" />
      <div className="flex min-w-0 flex-col gap-1">
        <p className="font-semibold">
          {target.service} <code>{target.model}</code>
        </p>
        <p className="text-sm">{restCause(target.cause)}</p>
        <p className="text-sm text-text-2">
          {target.until != null ? (
            <Trans>
              Back {fromNow(target.until, now)}, at {timeOfDay(target.until)}.
            </Trans>
          ) : null}{' '}
          {target.key === '' ? (
            <Trans>Route {route}.</Trans>
          ) : (
            <Trans>
              Route {route}, key {target.key}.
            </Trans>
          )}
        </p>
      </div>
      <Badge tone="warn" className="ms-auto shrink-0">
        <Trans>Resting</Trans>
      </Badge>
    </div>
  );
}

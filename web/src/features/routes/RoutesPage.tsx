/**
 * Routes: each chain of the settings file, which apps name as their model,
 * with its steps and the services each step tries.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { ArrowDown, Mic, Route as RouteIcon, Volume2 } from 'lucide-react';
import { routesQuery, type Route, useSignedIn } from '../../api/admin';
import { splitTarget } from '../../api/names';
import { useTitle } from '../../app/useTitle';
import { seconds } from '../../i18n/format';
import { Badge } from '../../ui/Badge';
import { CodeBlock } from '../../ui/CodeBlock';
import { EmptyState } from '../../ui/EmptyState';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { ServiceBadge } from '../../ui/ServiceBadge';
import { StrategyText } from '../services/ServicesPage';
import { LoadState } from '../shared/LoadState';

const FIRST_ROUTE = [
  '[chains.everyday-listening]',
  'kind = "stt"',
  'deadline_ms = 30000',
  '',
  '[[chains.everyday-listening.steps]]',
  'targets = ["groq/whisper-large-v3-turbo", "groq/whisper-large-v3"]',
].join('\n');

export function RoutesPage() {
  const { t } = useLingui();
  useTitle(t`Routes`);
  const signedIn = useSignedIn();
  const routes = useQuery({ ...routesQuery, enabled: signedIn });
  return (
    <>
      <PageHeader
        area="routes"
        icon={<RouteIcon className="size-7" />}
        title={<Trans>Routes</Trans>}
      >
        <Trans>
          A route is a name an app asks for. The gateway tries its services in order and moves on
          when one fails.
        </Trans>
      </PageHeader>
      <LoadState query={routes}>
        {(list) =>
          list.length === 0 ? (
            <EmptyState
              icon={<RouteIcon className="size-8" />}
              title={<Trans>No routes yet</Trans>}
            >
              <p>
                <Trans>
                  Apps can still name a service and model directly, such as
                  groq/whisper-large-v3-turbo. A route adds a fallback.
                </Trans>
              </p>
              <CodeBlock label={t`In config.toml`} code={FIRST_ROUTE} />
            </EmptyState>
          ) : (
            <ul className="m-0 grid list-none gap-5 p-0">
              {list.map((route) => (
                <li key={route.name}>
                  <RouteCard route={route} />
                </li>
              ))}
            </ul>
          )
        }
      </LoadState>
    </>
  );
}

function RouteCard({ route }: { route: Route }) {
  const headingId = `route-${route.name}`;
  const speaks = route.kind === 'tts';
  return (
    <Panel aria-labelledby={headingId} className="gap-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h2 id={headingId} className="m-0 text-xl">
            {route.display_name ?? route.name}
          </h2>
          <p className="text-sm text-text-2">
            <Trans>
              Apps send <code>{route.name}</code> as the model.
            </Trans>
          </p>
        </div>
        <Badge tone="info">
          {speaks ? (
            <>
              <Volume2 aria-hidden="true" className="size-3.5" />
              <Trans>Text to speech</Trans>
            </>
          ) : (
            <>
              <Mic aria-hidden="true" className="size-3.5" />
              <Trans>Speech to text</Trans>
            </>
          )}
        </Badge>
      </div>
      <ol className="m-0 flex list-none flex-col gap-2 p-0">
        {route.steps.map((step, index) => (
          <li key={index} className="flex flex-col gap-2">
            {index > 0 ? (
              <p className="flex items-center gap-2 text-sm text-text-2">
                <ArrowDown aria-hidden="true" className="size-4" />
                <Trans>If every service above fails</Trans>
              </p>
            ) : null}
            <div className="flex flex-col gap-2 rounded-2xl bg-subtle p-3">
              <p className="text-sm font-semibold">
                <Trans>
                  Step {index + 1}, up to {seconds(step.deadline_ms / 1000)}
                </Trans>
              </p>
              <ul className="m-0 flex list-none flex-wrap gap-2 p-0">
                {step.targets.map((target) => {
                  const { entry: service, model } = splitTarget(target);
                  return (
                    <li
                      key={target}
                      className="flex items-center gap-2 rounded-xl bg-panel px-2 py-1.5 shadow-panel"
                    >
                      <ServiceBadge entry={service} size="small" />
                      <span className="text-sm">
                        <span className="font-semibold">{service}</span> <code>{model}</code>
                      </span>
                    </li>
                  );
                })}
              </ul>
              {step.targets.length > 1 ? (
                <p className="text-sm text-text-2">
                  <StrategyText strategy={step.strategy} />
                </p>
              ) : null}
            </div>
          </li>
        ))}
      </ol>
      <ul className="m-0 flex list-none flex-wrap gap-2 p-0">
        <Switch on={route.retry} label={<Trans>Tries a failed service again</Trans>} />
        <Switch on={route.fallback} label={<Trans>Moves on when a service fails</Trans>} />
        <Switch on={route.health} label={<Trans>Rests a service that keeps failing</Trans>} />
      </ul>
      <p className="text-sm text-text-2">
        <Trans>Gives up after {seconds(route.deadline_ms / 1000)} in all.</Trans>
      </p>
    </Panel>
  );
}

function Switch({ on, label }: { on: boolean; label: React.ReactNode }) {
  return (
    <li>
      <Badge tone={on ? 'ok' : 'neutral'}>
        {label}: {on ? <Trans>on</Trans> : <Trans>off</Trans>}
      </Badge>
    </li>
  );
}

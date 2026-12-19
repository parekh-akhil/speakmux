/**
 * Services: each provider entry of the settings file, with its keys by the
 * name of their variable and the models it serves. Read-only for now:
 * services are added and changed in the file, then the gateway restarted.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { Boxes, KeyRound } from 'lucide-react';
import { servicesQuery, type Service, useSignedIn } from '../../api/admin';
import { serviceName, serviceOf } from '../../api/names';
import { useTitle } from '../../app/useTitle';
import { Badge } from '../../ui/Badge';
import { CodeBlock } from '../../ui/CodeBlock';
import { EmptyState } from '../../ui/EmptyState';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { ServiceBadge } from '../../ui/ServiceBadge';
import { LoadState } from '../shared/LoadState';

/** The lines a settings file adds for a first service. */
const FIRST_SERVICE = ['[providers.groq]', 'credentials = ["env:GROQ_API_KEY"]'].join('\n');

export function ServicesPage() {
  const { t } = useLingui();
  useTitle(t`Services`);
  const signedIn = useSignedIn();
  const services = useQuery({ ...servicesQuery, enabled: signedIn });
  return (
    <>
      <PageHeader
        area="services"
        icon={<Boxes className="size-7" />}
        title={<Trans>Services</Trans>}
      >
        <Trans>
          The speech services this gateway can call, and the keys it calls them with. For now they
          are set in the settings file.
        </Trans>
      </PageHeader>
      <LoadState query={services}>
        {(list) =>
          list.length === 0 ? (
            <EmptyState icon={<Boxes className="size-8" />} title={<Trans>No services yet</Trans>}>
              <p>
                <Trans>
                  Add one to the settings file, set its key in an environment variable, and start
                  the gateway again.
                </Trans>
              </p>
              <CodeBlock label={t`In config.toml`} code={FIRST_SERVICE} />
            </EmptyState>
          ) : (
            <ul className="m-0 grid list-none gap-5 p-0 desktop:grid-cols-2">
              {list.map((service) => (
                <li key={service.name}>
                  <ServiceCard service={service} />
                </li>
              ))}
            </ul>
          )
        }
      </LoadState>
    </>
  );
}

function ServiceCard({ service }: { service: Service }) {
  const shown = service.display_name ?? serviceName(service.name);
  const listens = service.models.filter((model) => model.side === 'stt');
  const speaks = service.models.filter((model) => model.side === 'tts');
  const headingId = `service-${service.name}`;
  return (
    <Panel aria-labelledby={headingId} className="h-full gap-4">
      <div className="flex items-start gap-3">
        <ServiceBadge entry={serviceOf(service.kind) ? service.kind : service.name} />
        <div className="flex min-w-0 flex-col">
          <h2 id={headingId} className="m-0 text-xl">
            {shown}
          </h2>
          <p className="text-sm text-text-2">
            <Trans>
              <code>{service.name}</code> in the file, kind <code>{service.kind}</code>
            </Trans>
          </p>
        </div>
      </div>
      {service.base_url ? (
        <p className="break-all text-sm text-text-2">
          <Trans>Address:</Trans> <code>{service.base_url}</code>
        </p>
      ) : null}
      <div className="flex flex-col gap-2">
        <h3 className="m-0 text-base">
          <Trans>Keys</Trans>
        </h3>
        <ul className="m-0 flex list-none flex-wrap gap-2 p-0">
          {service.keys.map((key) => (
            <li key={key}>
              <Badge tone="neutral">
                <KeyRound aria-hidden="true" className="size-3.5" />
                <code>{key}</code>
              </Badge>
            </li>
          ))}
        </ul>
        {service.keys.length > 1 ? (
          <p className="text-sm text-text-2">
            <StrategyText strategy={service.strategy} />
          </p>
        ) : null}
      </div>
      <ModelList title={<Trans>Listens with</Trans>} models={listens.map((model) => model.id)} />
      <ModelList title={<Trans>Speaks with</Trans>} models={speaks.map((model) => model.id)} />
    </Panel>
  );
}

function ModelList({ title, models }: { title: React.ReactNode; models: string[] }) {
  if (models.length === 0) return null;
  return (
    <div className="flex flex-col gap-2">
      <h3 className="m-0 text-base">{title}</h3>
      <ul className="m-0 flex list-none flex-wrap gap-2 p-0">
        {models.map((model) => (
          <li key={model}>
            <code className="rounded-lg bg-subtle px-2 py-1 text-sm">{model}</code>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** What a strategy does, in words. */
export function StrategyText({ strategy }: { strategy: string }) {
  switch (strategy) {
    case 'round_robin':
      return <Trans>Takes turns: each request starts one further along.</Trans>;
    case 'latency':
      return <Trans>Fastest first, by how long recent calls took.</Trans>;
    default:
      return <Trans>In order: the first, then the next if it fails.</Trans>;
  }
}

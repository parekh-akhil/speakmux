/**
 * Services: each provider entry of the settings file, with its keys and the
 * models it serves. While the gateway runs from a settings file, a service
 * can be added in three steps, its keys tested, added, turned off and on,
 * and its name changed; each change is saved to the file and used by the
 * next request, with Undo.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { Boxes, KeyRound, Plus } from 'lucide-react';
import { useState } from 'react';
import { type Service, type ServiceKey, servicesQuery, useSignedIn } from '../../api/admin';
import { serviceName, serviceOf } from '../../api/names';
import { useTitle } from '../../app/useTitle';
import { shortDay } from '../../i18n/format';
import { Badge } from '../../ui/Badge';
import { Button } from '../../ui/Button';
import { CodeBlock } from '../../ui/CodeBlock';
import { Dialog } from '../../ui/Dialog';
import { EmptyState } from '../../ui/EmptyState';
import { TextField } from '../../ui/Field';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { ServiceBadge } from '../../ui/ServiceBadge';
import {
  KeyFields,
  type KeyDraft,
  KeyTest,
  TestResult,
  isComplete,
  keyBody,
  suggestedName,
} from '../settings/KeyFields';
import { Refused, type Settings, SettingsOutcome, useSettings } from '../settings/useSettings';
import { LoadState } from '../shared/LoadState';
import { AddService } from './AddService';

/** The lines a settings file adds for a first service. */
const FIRST_SERVICE = ['[providers.groq]', 'credentials = ["env:GROQ_API_KEY"]'].join('\n');

export function ServicesPage() {
  const { t } = useLingui();
  useTitle(t`Services`);
  const signedIn = useSignedIn();
  const services = useQuery({ ...servicesQuery, enabled: signedIn });
  const settings = useSettings();
  const [adding, setAdding] = useState(false);
  return (
    <>
      <PageHeader
        area="services"
        icon={<Boxes className="size-7" />}
        title={<Trans>Services</Trans>}
        action={
          settings.canChange ? (
            <Button
              variant="primary"
              onPress={() => {
                settings.dismiss();
                setAdding(true);
              }}
            >
              <Plus aria-hidden="true" className="size-4" />
              <Trans>Add a service</Trans>
            </Button>
          ) : undefined
        }
      >
        <Trans>The speech services this gateway can call, and the keys it calls them with.</Trans>
      </PageHeader>
      <SettingsOutcome settings={settings} />
      <LoadState query={services}>
        {(list) =>
          list.length === 0 ? (
            <EmptyState icon={<Boxes className="size-8" />} title={<Trans>No services yet</Trans>}>
              {settings.canChange ? (
                <p>
                  <Trans>Add one with its key, and the gateway can call it at once.</Trans>
                </p>
              ) : (
                <>
                  <p>
                    <Trans>
                      Add one to the settings file, set its key in an environment variable, and
                      start the gateway again.
                    </Trans>
                  </p>
                  <CodeBlock label={t`In config.toml`} code={FIRST_SERVICE} />
                </>
              )}
            </EmptyState>
          ) : (
            <ul className="m-0 grid list-none gap-5 p-0 desktop:grid-cols-2">
              {list.map((service) => (
                <li key={service.name}>
                  <ServiceCard service={service} settings={settings} />
                </li>
              ))}
            </ul>
          )
        }
      </LoadState>
      {adding ? (
        <AddService
          taken={services.data?.map((service) => service.name) ?? []}
          settings={settings}
          onClose={() => setAdding(false)}
        />
      ) : null}
    </>
  );
}

function ServiceCard({ service, settings }: { service: Service; settings: Settings }) {
  const shown = service.display_name ?? serviceName(service.name);
  const listens = service.models.filter((model) => model.side === 'stt');
  const speaks = service.models.filter((model) => model.side === 'tts');
  const headingId = `service-${service.name}`;
  const on = service.keys.filter((key) => key.on);
  const [dialog, setDialog] = useState<'rename' | 'key' | 'remove' | null>(null);
  const open = (which: 'rename' | 'key' | 'remove') => {
    settings.dismiss();
    setDialog(which);
  };
  return (
    <Panel aria-labelledby={headingId} className="h-full gap-4">
      <div className="flex items-start gap-3">
        <ServiceBadge entry={serviceOf(service.kind) ? service.kind : service.name} />
        <div className="flex min-w-0 flex-1 flex-col">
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
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {service.keys.map((key) => (
            <li key={key.key}>
              <KeyRow
                service={service}
                serviceKey={key}
                settings={settings}
                isLast={key.on && on.length === 1}
              />
            </li>
          ))}
        </ul>
        {on.length > 1 ? (
          <p className="text-sm text-text-2">
            <StrategyText strategy={service.strategy} />
          </p>
        ) : null}
      </div>
      <ModelList title={<Trans>Listens with</Trans>} models={listens.map((model) => model.id)} />
      <ModelList title={<Trans>Speaks with</Trans>} models={speaks.map((model) => model.id)} />
      {settings.canChange ? (
        <div className="mt-auto flex flex-wrap gap-2">
          <Button onPress={() => open('key')}>
            <KeyRound aria-hidden="true" className="size-4" />
            <Trans>Add a key</Trans>
          </Button>
          <Button variant="quiet" onPress={() => open('rename')}>
            <Trans>Rename</Trans>
          </Button>
          <Button variant="danger" onPress={() => open('remove')}>
            <Trans>Remove</Trans>
          </Button>
        </div>
      ) : null}
      {dialog === 'rename' ? (
        <Rename service={service} settings={settings} onClose={() => setDialog(null)} />
      ) : null}
      {dialog === 'key' ? (
        <AddKey service={service} settings={settings} onClose={() => setDialog(null)} />
      ) : null}
      {dialog === 'remove' ? (
        <Remove service={service} settings={settings} onClose={() => setDialog(null)} />
      ) : null}
    </Panel>
  );
}

/** One key: where it comes from, its last test, and Test and Turn off. */
function KeyRow({
  service,
  serviceKey: key,
  settings,
  isLast,
}: {
  service: Service;
  serviceKey: ServiceKey;
  settings: Settings;
  isLast: boolean;
}) {
  const { t } = useLingui();
  const toggle = () =>
    void settings.save([
      key.on
        ? { op: 'remove_key', service: service.name, key: key.key }
        : {
            op: 'add_key',
            service: service.name,
            key: key.source === 'secret' ? { secret: key.name } : { env: key.name },
          },
    ]);
  return (
    <div className="flex flex-col gap-2 rounded-2xl bg-subtle p-3">
      <div className="flex flex-wrap items-center gap-2">
        <KeyRound aria-hidden="true" className="size-4 text-text-2" />
        <code className="font-semibold">{key.name}</code>
        {key.last_four ? (
          <span className="text-sm text-text-2" aria-label={t`ending in ${key.last_four}`}>
            …{key.last_four}
          </span>
        ) : null}
        {!key.on ? <Badge tone="neutral">{t`Off`}</Badge> : null}
        {!key.set ? <Badge tone="warn">{t`Not set`}</Badge> : null}
        {key.test ? <TestResult tested={key.test} withTime /> : null}
      </div>
      <p className="text-sm text-text-2">
        {key.source === 'secret' ? (
          key.added_at != null ? (
            <Trans>Kept by speakmux, added {shortDay(key.added_at)}</Trans>
          ) : (
            <Trans>Kept by speakmux</Trans>
          )
        ) : (
          <Trans>Read from the environment variable</Trans>
        )}
      </p>
      {settings.canChange ? (
        <div className="flex flex-wrap items-center gap-2">
          {key.set ? (
            <KeyTest label={<Trans>Test</Trans>} toTest={{ service: service.name, key: key.key }} />
          ) : null}
          {isLast ? (
            <span className="text-sm text-text-2">
              <Trans>A service needs one key on. Remove the service instead.</Trans>
            </span>
          ) : (
            <Button variant="quiet" isDisabled={settings.busy} onPress={toggle}>
              {key.on ? <Trans>Turn off</Trans> : <Trans>Turn on</Trans>}
            </Button>
          )}
        </div>
      ) : null}
    </div>
  );
}

function Rename({
  service,
  settings,
  onClose,
}: {
  service: Service;
  settings: Settings;
  onClose: () => void;
}) {
  const { t } = useLingui();
  const [name, setName] = useState(service.display_name ?? '');
  return (
    <Dialog title={<Trans>Rename {service.name}</Trans>} isOpen onOpenChange={onClose}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          void settings
            .save([
              {
                op: 'service_display_name',
                service: service.name,
                display_name: name.trim() === '' ? null : name.trim(),
              },
            ])
            .then(onClose);
        }}
      >
        <TextField
          label={t`Name on this page`}
          value={name}
          onChange={setName}
          hint={<Trans>Leave it empty to show {serviceName(service.name)}.</Trans>}
        />
        <div className="flex justify-end gap-2">
          <Button variant="quiet" onPress={onClose}>
            <Trans>Cancel</Trans>
          </Button>
          <Button variant="primary" type="submit" isPending={settings.busy}>
            <Trans>Save</Trans>
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

function AddKey({
  service,
  settings,
  onClose,
}: {
  service: Service;
  settings: Settings;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState<KeyDraft>({
    source: 'paste',
    value: '',
    name: suggestedName(
      service.name,
      service.keys.map((key) => key.name),
    ),
  });
  const complete = isComplete(draft);
  return (
    <Dialog
      title={<Trans>Add a key to {service.display_name ?? serviceName(service.name)}</Trans>}
      isOpen
      onOpenChange={onClose}
    >
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (!complete) return;
          void settings
            .save([{ op: 'add_key', service: service.name, key: keyBody(draft) }])
            .then((saved) => {
              if (saved) onClose();
            });
        }}
      >
        <KeyFields draft={draft} onChange={setDraft} />
        <KeyTest
          toTest={
            complete
              ? { kind: service.kind, base_url: service.base_url ?? null, key: keyBody(draft) }
              : null
          }
        />
        <p className="text-sm text-text-2">
          <Trans>It is tried after the keys the service has.</Trans>
        </p>
        <Refused settings={settings} />
        <div className="flex justify-end gap-2">
          <Button variant="quiet" onPress={onClose}>
            <Trans>Cancel</Trans>
          </Button>
          <Button variant="primary" type="submit" isDisabled={!complete} isPending={settings.busy}>
            <Trans>Add the key</Trans>
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

function Remove({
  service,
  settings,
  onClose,
}: {
  service: Service;
  settings: Settings;
  onClose: () => void;
}) {
  const shown = service.display_name ?? serviceName(service.name);
  return (
    <Dialog title={<Trans>Remove {shown}?</Trans>} isOpen onOpenChange={onClose}>
      <p>
        <Trans>
          The gateway stops calling it. A route that uses it has to change first. Undo brings it
          back.
        </Trans>
      </p>
      <div className="flex justify-end gap-2">
        <Button variant="quiet" onPress={onClose}>
          <Trans>Cancel</Trans>
        </Button>
        <Button
          variant="danger"
          isPending={settings.busy}
          onPress={() =>
            void settings.save([{ op: 'remove_service', name: service.name }]).then(onClose)
          }
        >
          <Trans>Remove</Trans>
        </Button>
      </div>
    </Dialog>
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

/**
 * Routes: each chain of the settings file, which apps name as their model,
 * with its steps and the services each step tries, then the voice names
 * and the language settings. While the gateway runs from a settings file,
 * a route is added, steps and services move up and down, a step gets another service or a
 * service another model, picked from what its key may use, switches turn on
 * and off, a route gets a name and a speech route its default voice and
 * language, and voice
 * names are added and changed; the changes wait in a bar with Save and
 * Discard, and Save applies them to the next request.
 */
import { Plural, Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { ArrowDown, ArrowUp, Mic, Pencil, Plus, Route as RouteIcon, Volume2 } from 'lucide-react';
import { useState } from 'react';
import {
  type AliasItem,
  type Route,
  type Service,
  routesQuery,
  servicesQuery,
  useSignedIn,
  voicesQuery,
} from '../../api/admin';
import { splitTarget } from '../../api/names';
import { useTitle } from '../../app/useTitle';
import { languageName, seconds } from '../../i18n/format';
import { Badge } from '../../ui/Badge';
import { Button } from '../../ui/Button';
import { CodeBlock } from '../../ui/CodeBlock';
import { Dialog } from '../../ui/Dialog';
import { EmptyState } from '../../ui/EmptyState';
import { TextField } from '../../ui/Field';
import { IconButton } from '../../ui/IconButton';
import { Select } from '../../ui/Select';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { ServiceBadge } from '../../ui/ServiceBadge';
import { Switch } from '../../ui/Switch';
import { OfferText, StrategyText } from '../services/ServicesPage';
import { type Settings, SettingsOutcome, useSettings } from '../settings/useSettings';
import { LoadState } from '../shared/LoadState';
import { byOffer, offerOf } from '../shared/keyModels';
import { AddRoute } from './AddRoute';
import { LanguageSection } from './LanguageSection';
import { VoicesSection, aliasName } from './VoicesSection';
import { type PageChange, type RouteChange, add, preview, previewVoices } from './edits';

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
  const voices = useQuery({ ...voicesQuery, enabled: signedIn });
  const services = useQuery({ ...servicesQuery, enabled: signedIn });
  const settings = useSettings();
  const [changes, setChanges] = useState<PageChange[]>([]);
  const [adding, setAdding] = useState(false);
  const change = (next: PageChange[]) => {
    settings.dismiss();
    setChanges((before) =>
      next.reduce((list, one) => add(routes.data ?? [], voices.data, list, one), before),
    );
  };
  const shownVoices = voices.data ? previewVoices(voices.data, changes) : undefined;
  return (
    <>
      <PageHeader
        area="routes"
        icon={<RouteIcon className="size-7" />}
        title={<Trans>Routes</Trans>}
        action={
          settings.canChange ? (
            <Button
              variant="primary"
              isDisabled={changes.length > 0}
              onPress={() => {
                settings.dismiss();
                setAdding(true);
              }}
            >
              <Plus aria-hidden="true" className="size-4" />
              <Trans>Add a route</Trans>
            </Button>
          ) : undefined
        }
      >
        <Trans>
          A route is a name an app asks for. The gateway tries its services in order and moves on
          when one fails.
        </Trans>
      </PageHeader>
      <SettingsOutcome settings={settings} />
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
              {settings.canChange ? null : (
                <CodeBlock label={t`In config.toml`} code={FIRST_ROUTE} />
              )}
            </EmptyState>
          ) : (
            <ul className="m-0 grid list-none gap-5 p-0">
              {preview(list, changes).map((route) => (
                <li key={route.name}>
                  <RouteCard
                    route={route}
                    services={services.data ?? []}
                    aliases={shownVoices?.aliases ?? []}
                    editable={settings.canChange}
                    onChange={(one) => change([one])}
                  />
                </li>
              ))}
            </ul>
          )
        }
      </LoadState>
      {shownVoices && routes.data ? (
        <div className="mt-5 grid gap-5">
          <VoicesSection
            voices={shownVoices}
            routes={preview(routes.data, changes)}
            editable={settings.canChange}
            onChange={change}
          />
          <LanguageSection
            language={shownVoices.language}
            routes={routes.data}
            editable={settings.canChange}
            onChange={change}
          />
        </div>
      ) : null}
      {adding && routes.data && services.data ? (
        <AddRoute
          routes={routes.data}
          services={services.data}
          aliases={(voices.data?.aliases ?? []).map((alias) => alias.name)}
          settings={settings}
          onClose={() => setAdding(false)}
        />
      ) : null}
      {changes.length > 0 ? (
        <SaveBar
          count={changes.length}
          settings={settings}
          onDiscard={() => setChanges([])}
          onSave={() =>
            void settings.save(changes).then((saved) => {
              if (saved) setChanges([]);
            })
          }
        />
      ) : null}
    </>
  );
}

/** The changes not saved yet, with Save and Discard. */
function SaveBar({
  count,
  settings,
  onSave,
  onDiscard,
}: {
  count: number;
  settings: Settings;
  onSave: () => void;
  onDiscard: () => void;
}) {
  const { t } = useLingui();
  return (
    <div
      role="region"
      aria-label={t`Changes not saved`}
      className="sm-pop sticky bottom-[calc(env(safe-area-inset-bottom)+5.5rem)] z-30 mt-5 flex flex-wrap items-center justify-between gap-3 rounded-panel bg-panel px-5 py-3 shadow-overlay tablet:bottom-4"
    >
      <p className="font-semibold">
        <Plural value={count} one="# change not saved yet" other="# changes not saved yet" />
      </p>
      <div className="flex gap-2">
        <Button variant="quiet" onPress={onDiscard} isDisabled={settings.busy}>
          <Trans>Discard</Trans>
        </Button>
        <Button variant="primary" onPress={onSave} isDisabled={settings.busy}>
          <Trans>Save</Trans>
        </Button>
      </div>
    </div>
  );
}

/** A target being picked: added to a step, or put in the place of one. */
interface Picking {
  step: number;
  /** The place of the target it replaces; none to add one. */
  place: number | null;
}

function RouteCard({
  route,
  services,
  aliases,
  editable,
  onChange,
}: {
  route: Route;
  services: Service[];
  aliases: AliasItem[];
  editable: boolean;
  onChange: (change: RouteChange) => void;
}) {
  const { t } = useLingui();
  const headingId = `route-${route.name}`;
  const speaks = route.kind === 'tts';
  const side = speaks ? 'tts' : 'stt';
  const [renaming, setRenaming] = useState(false);
  const [picking, setPicking] = useState<Picking | null>(null);
  const [defaults, setDefaults] = useState(false);
  const shownName = route.display_name ?? route.name;
  return (
    <Panel aria-labelledby={headingId} className="gap-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h2 id={headingId} className="m-0 text-xl">
            {shownName}
          </h2>
          <p className="text-sm text-text-2">
            <Trans>
              Apps send <code>{route.name}</code> as the model.
            </Trans>
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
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
          {editable ? (
            <Button variant="quiet" onPress={() => setRenaming(true)}>
              <Trans>Rename</Trans>
            </Button>
          ) : null}
        </div>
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
              <div className="flex items-center justify-between gap-2">
                <p className="text-sm font-semibold">
                  <Trans>
                    Step {index + 1}, up to {seconds(step.deadline_ms / 1000)}
                  </Trans>
                </p>
                {editable && route.steps.length > 1 ? (
                  <Mover
                    upLabel={t`Move step ${index + 1} of ${shownName} up`}
                    downLabel={t`Move step ${index + 1} of ${shownName} down`}
                    index={index}
                    count={route.steps.length}
                    onMove={(to) =>
                      onChange({ op: 'move_step', route: route.name, from: index, to })
                    }
                  />
                ) : null}
              </div>
              <ol className="m-0 flex list-none flex-col gap-2 p-0">
                {step.targets.map((target, place) => {
                  const { entry: service, model } = splitTarget(target);
                  const found = services.find((entry) => entry.name === service);
                  const offer = found ? offerOf(found, model, side) : 'unknown';
                  return (
                    <li
                      key={target}
                      className="flex flex-wrap items-center gap-2 rounded-xl bg-panel px-2 py-1.5 shadow-panel"
                    >
                      <ServiceBadge entry={service} size="small" />
                      <span className="min-w-0 flex-1 text-sm break-all">
                        <span className="font-semibold">{service}</span> <code>{model}</code>
                      </span>
                      {offer === 'not_offered' ? (
                        <Badge tone="warn">{t`Its key can't use this model`}</Badge>
                      ) : null}
                      {editable ? (
                        <IconButton
                          label={t`Change ${target}`}
                          onPress={() => setPicking({ step: index, place })}
                        >
                          <Pencil aria-hidden="true" className="size-4" />
                        </IconButton>
                      ) : null}
                      {editable && step.targets.length > 1 ? (
                        <Mover
                          upLabel={t`Try ${target} earlier`}
                          downLabel={t`Try ${target} later`}
                          index={place}
                          count={step.targets.length}
                          onMove={(to) =>
                            onChange({
                              op: 'move_target',
                              route: route.name,
                              step: index,
                              from: place,
                              to,
                            })
                          }
                        />
                      ) : null}
                    </li>
                  );
                })}
              </ol>
              {step.targets.length > 1 ? (
                <p className="text-sm text-text-2">
                  <StrategyText strategy={step.strategy} />
                </p>
              ) : null}
              {editable ? (
                <div>
                  <Button variant="quiet" onPress={() => setPicking({ step: index, place: null })}>
                    <Plus aria-hidden="true" className="size-4" />
                    <Trans>Add a service to step {index + 1}</Trans>
                  </Button>
                </div>
              ) : null}
            </div>
          </li>
        ))}
      </ol>
      {editable ? (
        <div className="flex flex-col gap-1">
          <Toggle route={route} name="retry" onChange={onChange}>
            <Trans>Tries a failed service again</Trans>
          </Toggle>
          <Toggle route={route} name="fallback" onChange={onChange}>
            <Trans>Moves on when a service fails</Trans>
          </Toggle>
          <Toggle route={route} name="health" onChange={onChange}>
            <Trans>Rests a service that keeps failing</Trans>
          </Toggle>
        </div>
      ) : (
        <ul className="m-0 flex list-none flex-wrap gap-2 p-0">
          <State on={route.retry} label={<Trans>Tries a failed service again</Trans>} />
          <State on={route.fallback} label={<Trans>Moves on when a service fails</Trans>} />
          <State on={route.health} label={<Trans>Rests a service that keeps failing</Trans>} />
        </ul>
      )}
      <p className="text-sm text-text-2">
        <Trans>Gives up after {seconds(route.deadline_ms / 1000)} in all.</Trans>
      </p>
      {speaks ? (
        <div className="flex flex-wrap items-end justify-between gap-3 rounded-2xl bg-subtle p-3">
          <dl className="m-0 grid gap-1 text-sm">
            <div className="flex flex-wrap gap-1">
              <dt className="font-semibold">
                <Trans>Voice when the app names none:</Trans>
              </dt>
              <dd className="m-0">
                <VoiceText voice={route.default_voice ?? null} aliases={aliases} />
              </dd>
            </div>
            <div className="flex flex-wrap gap-1">
              <dt className="font-semibold">
                <Trans>Language when none is found:</Trans>
              </dt>
              <dd className="m-0">
                {route.default_language ? (
                  languageName(route.default_language)
                ) : (
                  <Trans>left to the service</Trans>
                )}
              </dd>
            </div>
          </dl>
          {editable ? (
            <Button variant="quiet" onPress={() => setDefaults(true)}>
              <Trans>Change defaults</Trans>
            </Button>
          ) : null}
        </div>
      ) : null}
      {picking ? (
        <PickTarget
          route={route}
          services={services}
          picking={picking}
          onChange={onChange}
          onClose={() => setPicking(null)}
        />
      ) : null}
      {renaming ? (
        <Rename route={route} onChange={onChange} onClose={() => setRenaming(false)} />
      ) : null}
      {defaults ? (
        <Defaults
          route={route}
          aliases={aliases}
          onChange={onChange}
          onClose={() => setDefaults(false)}
        />
      ) : null}
    </Panel>
  );
}

/** Move up and Move down, for an item at `index` of `count`. */
function Mover({
  upLabel,
  downLabel,
  index,
  count,
  onMove,
}: {
  upLabel: string;
  downLabel: string;
  index: number;
  count: number;
  onMove: (to: number) => void;
}) {
  return (
    <span className="flex gap-1">
      <IconButton
        label={upLabel}
        isDisabled={index === 0}
        onPress={() => onMove(index - 1)}
        className="size-9"
      >
        <ArrowUp aria-hidden="true" className="size-4" />
      </IconButton>
      <IconButton
        label={downLabel}
        isDisabled={index === count - 1}
        onPress={() => onMove(index + 1)}
        className="size-9"
      >
        <ArrowDown aria-hidden="true" className="size-4" />
      </IconButton>
    </span>
  );
}

function Toggle({
  route,
  name,
  onChange,
  children,
}: {
  route: Route;
  name: 'retry' | 'fallback' | 'health';
  onChange: (change: RouteChange) => void;
  children: React.ReactNode;
}) {
  return (
    <Switch
      isSelected={route[name]}
      onChange={(on) => onChange({ op: 'switch', route: route.name, switch: name, on })}
    >
      {children}
    </Switch>
  );
}

function Rename({
  route,
  onChange,
  onClose,
}: {
  route: Route;
  onChange: (change: RouteChange) => void;
  onClose: () => void;
}) {
  const { t } = useLingui();
  const [name, setName] = useState(route.display_name ?? '');
  return (
    <Dialog title={<Trans>Rename {route.name}</Trans>} isOpen onOpenChange={onClose}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          onChange({
            op: 'route_display_name',
            route: route.name,
            display_name: name.trim() === '' ? null : name.trim(),
          });
          onClose();
        }}
      >
        <TextField
          label={t`Name on this page`}
          value={name}
          onChange={setName}
          hint={<Trans>Apps still send {route.name}. Leave it empty to show that.</Trans>}
        />
        <div className="flex justify-end gap-2">
          <Button variant="quiet" onPress={onClose}>
            <Trans>Cancel</Trans>
          </Button>
          <Button variant="primary" type="submit">
            <Trans>Done</Trans>
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

/** A route's default voice: an alias by its name, or a service's own voice. */
function VoiceText({ voice, aliases }: { voice: string | null; aliases: AliasItem[] }) {
  if (voice === null) return <Trans>none, so the app must name one</Trans>;
  const alias = aliases.find((found) => found.name === voice);
  return alias ? <>{aliasName(alias)}</> : <code>{voice}</code>;
}

const OTHER = 'other-voice';
const NONE = 'no-voice';

/** Changes the default voice and the default language of a speech route. */
function Defaults({
  route,
  aliases,
  onChange,
  onClose,
}: {
  route: Route;
  aliases: AliasItem[];
  onChange: (change: RouteChange) => void;
  onClose: () => void;
}) {
  const { t } = useLingui();
  const current = route.default_voice ?? null;
  const isAlias = current !== null && aliases.some((alias) => alias.name === current);
  const [picked, setPicked] = useState(
    current === null ? NONE : isAlias ? `alias:${current}` : OTHER,
  );
  const [other, setOther] = useState(isAlias ? '' : (current ?? ''));
  const [language, setLanguage] = useState(route.default_language ?? '');
  const options = [
    { id: NONE, label: t`None: apps must name a voice` },
    ...aliases.map((alias) => ({
      id: `alias:${alias.name}`,
      label: aliasName(alias),
      detail: alias.name,
      group: t`Voice names`,
    })),
    { id: OTHER, label: t`A service's own voice` },
  ];
  const voice =
    picked === NONE
      ? null
      : picked === OTHER
        ? other.trim() || null
        : picked.slice('alias:'.length);
  return (
    <Dialog
      title={<Trans>Defaults of {route.display_name ?? route.name}</Trans>}
      isOpen
      onOpenChange={onClose}
    >
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          onChange({ op: 'route_voice', route: route.name, voice });
          const code = language.trim();
          onChange({
            op: 'route_language',
            route: route.name,
            language: code === '' ? null : code,
          });
          onClose();
        }}
      >
        <Select
          label={t`Voice when the app names none`}
          options={options}
          value={picked}
          onChange={setPicked}
        />
        {picked === OTHER ? (
          <TextField
            label={t`Voice`}
            value={other}
            onChange={setOther}
            hint={<Trans>The name the services of this route give the voice.</Trans>}
          />
        ) : null}
        <TextField
          label={t`Language when none is found`}
          value={language}
          onChange={setLanguage}
          hint={<Trans>A code such as hi or en-GB. Empty to leave it to the service.</Trans>}
        />
        <div className="flex justify-end gap-2">
          <Button variant="quiet" onPress={onClose}>
            <Trans>Cancel</Trans>
          </Button>
          <Button variant="primary" type="submit">
            <Trans>Done</Trans>
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

/**
 * Picks a service and one of its models for a step: to add to it, or to put
 * in the place of one of its targets. The models its key may use come
 * first, and each says what the key's last test found.
 */
function PickTarget({
  route,
  services,
  picking,
  onChange,
  onClose,
}: {
  route: Route;
  services: Service[];
  picking: Picking;
  onChange: (change: RouteChange) => void;
  onClose: () => void;
}) {
  const { t } = useLingui();
  const side = route.kind === 'tts' ? 'tts' : 'stt';
  const step = route.steps[picking.step];
  const current = picking.place === null ? null : (step?.targets[picking.place] ?? null);
  const taken = (step?.targets ?? []).filter((target) => target !== current);
  const start = current ? splitTarget(current) : null;
  const modelsOf = (service: Service) => {
    const served = service.models
      .filter((model) => model.side === side)
      .map((model) => model.id)
      .filter((model) => !taken.includes(`${service.name}/${model}`));
    // The target being changed stays a choice, served or not.
    if (start && start.entry === service.name && !served.includes(start.model)) {
      served.push(start.model);
    }
    return byOffer(service, side, served);
  };
  const usable = services.filter((service) => modelsOf(service).length > 0);
  const [serviceName, setServiceName] = useState<string | null>(
    start?.entry ?? usable[0]?.name ?? null,
  );
  const service = usable.find((found) => found.name === serviceName);
  const models = service ? modelsOf(service) : [];
  const [model, setModel] = useState<string | null>(start?.model ?? models[0] ?? null);
  const picked = service && model && models.includes(model) ? model : null;
  const detail = (id: string) => {
    if (!service) return undefined;
    switch (offerOf(service, id, side)) {
      case 'can_use':
        return t`Its key can use it`;
      case 'not_offered':
        return t`Not offered to its key`;
      default:
        return undefined;
    }
  };
  return (
    <Dialog
      title={
        picking.place === null ? (
          <Trans>Add a service to step {picking.step + 1}</Trans>
        ) : (
          <Trans>Change {current}</Trans>
        )
      }
      isOpen
      onOpenChange={onClose}
    >
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (!service || !picked) return;
          const target = `${service.name}/${picked}`;
          if (picking.place === null) {
            onChange({ op: 'add_target', route: route.name, step: picking.step, target });
          } else if (target !== current) {
            onChange({
              op: 'replace_target',
              route: route.name,
              step: picking.step,
              place: picking.place,
              to: target,
            });
          }
          onClose();
        }}
      >
        {usable.length === 0 ? (
          <p>
            <Trans>No service has another model for this route. Add one on Services.</Trans>
          </p>
        ) : (
          <>
            <Select
              label={t`Service`}
              options={usable.map((found) => ({
                id: found.name,
                label: found.display_name ?? found.name,
              }))}
              value={service?.name ?? null}
              onChange={(name) => {
                setServiceName(name);
                const found = usable.find((entry) => entry.name === name);
                setModel(found ? (modelsOf(found)[0] ?? null) : null);
              }}
            />
            <Select
              label={t`Model`}
              options={models.map((id) => ({ id, label: id, detail: detail(id) }))}
              value={picked}
              onChange={setModel}
              hint={
                <Trans>
                  Test a key on Services to see which models it can use. Choose models there to
                  offer more.
                </Trans>
              }
            />
            {service && picked ? <OfferText offer={offerOf(service, picked, side)} /> : null}
          </>
        )}
        <div className="flex justify-end gap-2">
          <Button variant="quiet" onPress={onClose}>
            <Trans>Cancel</Trans>
          </Button>
          <Button variant="primary" type="submit" isDisabled={!picked}>
            <Trans>Done</Trans>
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

function State({ on, label }: { on: boolean; label: React.ReactNode }) {
  return (
    <li>
      <Badge tone={on ? 'ok' : 'neutral'}>
        {label}: {on ? <Trans>on</Trans> : <Trans>off</Trans>}
      </Badge>
    </li>
  );
}

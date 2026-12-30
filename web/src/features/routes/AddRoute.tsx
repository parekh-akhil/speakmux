/**
 * Makes a route on the Routes page: what it does, the name apps send, and
 * the services it tries, with a voice on each for a speech route. It is
 * saved at once; everything else is changed on its card.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { type Change, type Route, type Service, localModelsQuery } from '../../api/admin';
import type { Voices } from '../../api/gateway';
import { serviceName } from '../../api/names';
import { useVoices } from '../../api/queries';
import { languageName } from '../../i18n/format';
import { Button } from '../../ui/Button';
import { Dialog } from '../../ui/Dialog';
import { TextField } from '../../ui/Field';
import { Select, type SelectOption } from '../../ui/Select';
import { Refused, type Settings } from '../settings/useSettings';
import { byOffer } from '../shared/keyModels';

/** The rule for the name of a route. */
const ROUTE_NAME = /^[a-z0-9_-]{1,64}$/;

/** The entry of the list of second services that adds none. */
const NONE = 'none';

type Side = 'stt' | 'tts';

/** The voices of one service in `voices`, as options of a list. */
function voiceOptions(voices: Voices | undefined): SelectOption[] {
  return (voices?.groups ?? []).flatMap((group) =>
    group.voices.map((voice) => ({
      id: voice.id,
      label: voice.name,
      detail: voice.languages.map(languageName).join(', ') || undefined,
    })),
  );
}

export function AddRoute({
  routes,
  services,
  aliases,
  settings,
  onClose,
}: {
  routes: Route[];
  services: Service[];
  /** The voice names that are taken. */
  aliases: string[];
  settings: Settings;
  onClose: () => void;
}) {
  const { t } = useLingui();
  const local = useQuery({
    ...localModelsQuery,
    enabled: services.some((service) => service.kind === 'local'),
  });
  const absent = new Set(
    (local.data?.models ?? [])
      .filter((model) => model.state !== 'ready')
      .map((model) => model.name),
  );
  // A model of this computer that is not downloaded answers nothing yet.
  const targets = (side: Side): SelectOption[] =>
    services.flatMap((service) =>
      byOffer(
        service,
        side,
        service.models
          .filter((model) => model.side === side)
          .map((model) => model.id)
          .filter((model) => service.kind !== 'local' || !absent.has(model)),
      ).map((model) => ({
        id: `${service.name}/${model}`,
        label: `${service.display_name ?? serviceName(service.name)}, ${model}`,
      })),
    );
  const free = (side: Side) => {
    const usual = `default-${side}`;
    return routes.some((route) => route.name === usual) ? '' : usual;
  };
  // Until one is chosen, the side that has a service: the list of models on
  // this computer may still come in and change which that is.
  const [chosen, setSide] = useState<Side | null>(null);
  const side = chosen ?? (targets('stt').length === 0 && targets('tts').length > 0 ? 'tts' : 'stt');
  const [typed, setName] = useState<string | null>(null);
  const name = typed ?? free(side);
  const [first, setFirst] = useState<string | null>(null);
  const [second, setSecond] = useState(NONE);
  const [asked, setAsked] = useState(false);
  const options = targets(side);
  const picked = first ?? options[0]?.id ?? null;
  const others = options.filter((option) => option.id !== picked);
  const fallback = others.some((option) => option.id === second) ? second : null;
  const speaks = side === 'tts';
  const firstVoices = useVoices(speaks ? picked : null);
  const secondVoices = useVoices(speaks ? fallback : null);
  const [voices, setVoices] = useState<Record<string, string>>({});
  const spoken = (speaks ? [picked, fallback] : []).flatMap((target, place) => {
    if (target === null) return [];
    const found = place === 0 ? firstVoices : secondVoices;
    const choices = voiceOptions(found.data);
    return [{ target, choices, voice: voices[target] ?? choices[0]?.id ?? '' }];
  });
  const loading =
    speaks && ((picked && firstVoices.isLoading) || (fallback && secondVoices.isLoading));
  const problem = !ROUTE_NAME.test(name)
    ? t`Use lowercase letters, digits, - and _.`
    : routes.some((route) => route.name === name)
      ? t`There is a route of this name already.`
      : null;

  return (
    <Dialog title={<Trans>Add a route</Trans>} isOpen onOpenChange={onClose}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          setAsked(true);
          if (problem || !picked) return;
          const targets = fallback ? [picked, fallback] : [picked];
          const changes: Change[] = [{ op: 'add_route', name, side, targets }];
          const named = spoken.filter(({ voice }) => voice.trim() !== '');
          const alias = ['default', name, `${name}-voice`].find((free) => !aliases.includes(free));
          if (named.length > 0 && alias) {
            changes.push(
              {
                op: 'add_alias',
                name: alias,
                voices: named.map(({ target, voice }) => ({ target, voice: voice.trim() })),
              },
              { op: 'route_voice', route: name, voice: alias },
            );
          }
          void settings.save(changes).then((saved) => {
            if (saved) onClose();
          });
        }}
      >
        <Select
          label={t`What it does`}
          options={[
            { id: 'stt', label: t`Speech to text` },
            { id: 'tts', label: t`Text to speech` },
          ]}
          value={side}
          onChange={(value) => {
            const next = value as Side;
            setSide(next);
            setFirst(null);
            setSecond(NONE);
          }}
        />
        <TextField
          label={t`Name apps send`}
          value={name}
          onChange={setName}
          isInvalid={asked && problem !== null}
          errorMessage={problem ?? undefined}
          hint={<Trans>An app names it as its model.</Trans>}
        />
        {options.length === 0 ? (
          <p>
            <Trans>
              No service can do this yet. Add one on Services, or download a model for this computer
              there.
            </Trans>
          </p>
        ) : (
          <>
            <Select
              label={t`Try first`}
              options={options}
              value={picked}
              onChange={(target) => {
                setFirst(target);
                if (target === second) setSecond(NONE);
              }}
            />
            <Select
              label={t`When it fails, try`}
              options={[{ id: NONE, label: t`Nothing else` }, ...others]}
              value={second}
              onChange={setSecond}
              hint={<Trans>More can be added to the route later.</Trans>}
            />
            {spoken.map(({ target, choices, voice }) => {
              const label = t`Voice on ${options.find((option) => option.id === target)?.label}`;
              const choose = (id: string) => setVoices((before) => ({ ...before, [target]: id }));
              return choices.length > 0 ? (
                <Select
                  key={target}
                  label={label}
                  options={choices}
                  value={voice}
                  onChange={choose}
                />
              ) : (
                <TextField
                  key={target}
                  label={label}
                  value={voice}
                  onChange={choose}
                  hint={
                    <Trans>
                      The name the service gives a voice. Leave it empty if apps always name one.
                    </Trans>
                  }
                />
              );
            })}
          </>
        )}
        <Refused settings={settings} />
        <div className="flex justify-end gap-2">
          <Button variant="quiet" onPress={onClose}>
            <Trans>Cancel</Trans>
          </Button>
          <Button
            variant="primary"
            type="submit"
            isDisabled={
              options.length === 0 || local.isLoading || Boolean(loading) || settings.busy
            }
          >
            <Trans>Add the route</Trans>
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

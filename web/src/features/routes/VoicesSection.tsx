/**
 * Voices on the Routes page: each voice alias, a name apps send as their
 * voice that stands for one voice on each service, with the voice it has
 * on each. While the gateway runs from a settings file, an alias can be
 * added, renamed, given a name for this page and removed, and its voice on
 * each service changed; the changes wait in the page's Save bar.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { AlertTriangle, Plus } from 'lucide-react';
import { useState } from 'react';
import type { AliasItem, Route, VoiceSettings } from '../../api/admin';
import { serviceName, splitTarget } from '../../api/names';
import { languageName } from '../../i18n/format';
import { Badge } from '../../ui/Badge';
import { Button } from '../../ui/Button';
import { Dialog } from '../../ui/Dialog';
import { TextField } from '../../ui/Field';
import { Notice } from '../../ui/Notice';
import { Panel } from '../../ui/Panel';
import { TableScroll } from '../../ui/TableScroll';
import type { VoiceChange } from './edits';

/** The rule for the name of an alias, as for the names of routes. */
const ALIAS_NAME = /^[a-z0-9_-]{1,64}$/;

/** The name to show for a target: its service, and its model when it names one. */
export function targetLabel(target: string): string {
  const { entry, model } = splitTarget(target);
  return model ? `${serviceName(entry)}, ${model}` : serviceName(entry);
}

/** The name to show for an alias. */
export function aliasName(alias: AliasItem): string {
  return alias.display_name ?? alias.name;
}

/** The voice of `alias` for the written target `target`, if it has one. */
function voiceFor(alias: AliasItem, target: string): string | null {
  const { entry } = splitTarget(target);
  const exact = alias.voices.find((voice) => voice.target === target);
  const service = alias.voices.find((voice) => voice.target === entry);
  return (exact ?? service)?.voice ?? null;
}

/**
 * For each alias, the targets of each speech route it has no voice for: a
 * request for the alias skips them.
 */
function gaps(aliases: AliasItem[], routes: Route[]) {
  const found: { alias: AliasItem; route: Route; targets: string[] }[] = [];
  for (const alias of aliases) {
    for (const route of routes) {
      if (route.kind !== 'tts') continue;
      const targets = [...new Set(route.steps.flatMap((step) => step.targets))].filter(
        (target) => voiceFor(alias, target) === null,
      );
      if (targets.length > 0) found.push({ alias, route, targets });
    }
  }
  return found;
}

export function VoicesSection({
  voices,
  routes,
  editable,
  onChange,
}: {
  voices: VoiceSettings;
  routes: Route[];
  editable: boolean;
  onChange: (changes: VoiceChange[]) => void;
}) {
  const { t } = useLingui();
  const [editing, setEditing] = useState<AliasItem | 'new' | null>(null);
  const columns = [
    ...new Set(voices.aliases.flatMap((alias) => alias.voices.map((v) => v.target))),
  ].sort();
  const speechTargets = [
    ...new Set(
      routes
        .filter((route) => route.kind === 'tts')
        .flatMap((route) => route.steps.flatMap((step) => step.targets)),
    ),
  ];
  const candidates = [...new Set([...columns, ...speechTargets])].sort();
  const missing = gaps(voices.aliases, routes);
  return (
    <Panel aria-labelledby="voices-heading" className="gap-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex max-w-prose flex-col gap-1">
          <h2 id="voices-heading" className="m-0 text-xl">
            <Trans>Voices</Trans>
          </h2>
          <p className="text-sm text-text-2">
            <Trans>
              Give a voice one name, and choose what it sounds like on each service. Apps send that
              name as their voice, and whichever service answers uses its own matching voice.
            </Trans>
          </p>
        </div>
        {editable ? (
          <Button onPress={() => setEditing('new')}>
            <Plus aria-hidden="true" className="size-4" />
            <Trans>Add a voice</Trans>
          </Button>
        ) : null}
      </div>
      {voices.enabled ? null : (
        <Notice tone="info" title={<Trans>Voice names are switched off</Trans>}>
          <Trans>
            The settings file turns them off, so every voice an app sends goes to the service as
            written. They are still checked.
          </Trans>
        </Notice>
      )}
      {voices.aliases.length === 0 ? (
        <p className="text-sm text-text-2">
          <Trans>No voice names yet. Apps send each service&apos;s own voice.</Trans>
        </p>
      ) : (
        <TableScroll label={t`Table of voices`}>
          <table className="w-full border-collapse text-start">
            <thead>
              <tr className="text-sm text-text-2">
                <th scope="col" className="py-2 pe-4 text-start font-semibold">
                  <Trans>Voice name</Trans>
                </th>
                {columns.map((target) => (
                  <th key={target} scope="col" className="py-2 pe-4 text-start font-semibold">
                    {targetLabel(target)}
                  </th>
                ))}
                {editable ? (
                  <th scope="col" className="py-2 text-end font-semibold">
                    <span className="sr-only">
                      <Trans>Change</Trans>
                    </span>
                  </th>
                ) : null}
              </tr>
            </thead>
            <tbody>
              {voices.aliases.map((alias) => {
                const defaults = routes.filter((route) => route.default_voice === alias.name);
                return (
                  <tr key={alias.name} className="border-t border-border align-top">
                    <th scope="row" className="py-3 pe-4 text-start font-semibold">
                      <span className="flex flex-col gap-1">
                        <span>{aliasName(alias)}</span>
                        <code className="text-sm font-normal text-text-2">{alias.name}</code>
                        {defaults.map((route) => (
                          <Badge key={route.name} tone="info" className="w-fit">
                            <Trans>Default of {route.display_name ?? route.name}</Trans>
                          </Badge>
                        ))}
                      </span>
                    </th>
                    {columns.map((target) => {
                      const voice = alias.voices.find((entry) => entry.target === target);
                      return (
                        <td key={target} className="py-3 pe-4">
                          {voice ? (
                            <span className="flex flex-col gap-0.5">
                              <span>{voice.voice}</span>
                              {Object.entries(voice.languages).map(([code, name]) => (
                                <span key={code} className="text-sm text-text-2">
                                  <Trans>
                                    {languageName(code)}: {name}
                                  </Trans>
                                </span>
                              ))}
                            </span>
                          ) : (
                            <span className="text-text-2">
                              <Trans>None</Trans>
                            </span>
                          )}
                        </td>
                      );
                    })}
                    {editable ? (
                      <td className="py-2 text-end">
                        <Button
                          variant="quiet"
                          aria-label={t`Change ${aliasName(alias)}`}
                          onPress={() => setEditing(alias)}
                        >
                          <Trans>Change</Trans>
                        </Button>
                      </td>
                    ) : null}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </TableScroll>
      )}
      {missing.length > 0 ? (
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {missing.map(({ alias, route, targets }) => (
            <li key={`${alias.name}-${route.name}`} className="flex gap-2 text-sm text-warn">
              <AlertTriangle aria-hidden="true" className="mt-0.5 size-4 flex-none" />
              <span>
                <Trans>
                  {aliasName(alias)} has no voice for {targets.map(targetLabel).join(', ')}, which{' '}
                  {route.display_name ?? route.name} uses. A request for {aliasName(alias)} skips it
                  there.
                </Trans>
              </span>
            </li>
          ))}
        </ul>
      ) : null}
      {editing !== null ? (
        <AliasDialog
          alias={editing === 'new' ? null : editing}
          taken={voices.aliases.map((alias) => alias.name)}
          targets={candidates}
          usedBy={
            editing === 'new' ? [] : routes.filter((route) => route.default_voice === editing.name)
          }
          onChange={onChange}
          onClose={() => setEditing(null)}
        />
      ) : null}
    </Panel>
  );
}

/** Adds an alias, or changes or removes one. */
function AliasDialog({
  alias,
  taken,
  targets,
  usedBy,
  onChange,
  onClose,
}: {
  alias: AliasItem | null;
  taken: string[];
  targets: string[];
  usedBy: Route[];
  onChange: (changes: VoiceChange[]) => void;
  onClose: () => void;
}) {
  const { t } = useLingui();
  const [name, setName] = useState(alias?.name ?? '');
  const [shown, setShown] = useState(alias?.display_name ?? '');
  const [voices, setVoices] = useState<Record<string, string>>(() =>
    Object.fromEntries(
      targets.map((target) => [
        target,
        alias ? (alias.voices.find((v) => v.target === target)?.voice ?? '') : '',
      ]),
    ),
  );
  const [tried, setTried] = useState(false);
  const wanted = name.trim();
  const nameError = !ALIAS_NAME.test(wanted)
    ? t`Use lowercase letters, digits, - and _.`
    : wanted !== alias?.name && taken.includes(wanted)
      ? t`Another voice has this name.`
      : null;
  const filled = targets.filter((target) => (voices[target] ?? '').trim() !== '');
  const voicesError = filled.length === 0 ? t`Give it a voice on at least one service.` : null;

  const submit = () => {
    setTried(true);
    if (nameError !== null || voicesError !== null) return;
    const display = shown.trim() === '' ? null : shown.trim();
    if (alias === null) {
      onChange([
        {
          op: 'add_alias',
          name: wanted,
          display_name: display,
          voices: filled.map((target) => ({ target, voice: (voices[target] ?? '').trim() })),
        },
      ]);
      onClose();
      return;
    }
    const changes: VoiceChange[] = [];
    for (const target of targets) {
      const before = alias.voices.find((voice) => voice.target === target)?.voice ?? null;
      const typed = (voices[target] ?? '').trim();
      const after = typed === '' ? null : typed;
      if (before !== after) {
        changes.push({ op: 'alias_voice', alias: alias.name, target, voice: after });
      }
    }
    if ((alias.display_name ?? null) !== display) {
      changes.push({ op: 'alias_display_name', alias: alias.name, display_name: display });
    }
    if (wanted !== alias.name) changes.push({ op: 'rename_alias', from: alias.name, to: wanted });
    if (changes.length > 0) onChange(changes);
    onClose();
  };

  return (
    <Dialog
      title={alias === null ? <Trans>Add a voice</Trans> : <Trans>Change {aliasName(alias)}</Trans>}
      isOpen
      onOpenChange={onClose}
    >
      <form
        className="flex flex-col gap-4"
        noValidate
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <TextField
          label={t`Name apps send`}
          value={name}
          onChange={setName}
          isRequired
          isInvalid={tried && nameError !== null}
          errorMessage={nameError ?? undefined}
          hint={<Trans>Lowercase letters, digits, - and _, such as narrator.</Trans>}
        />
        <TextField
          label={t`Name on this page`}
          value={shown}
          onChange={setShown}
          hint={<Trans>Leave it empty to show the name apps send.</Trans>}
        />
        <fieldset className="m-0 flex flex-col gap-3 border-0 p-0">
          <legend className="mb-2 font-semibold">
            <Trans>Its voice on each service</Trans>
          </legend>
          {targets.length === 0 ? (
            <p className="text-sm text-text-2">
              <Trans>Add a speech route first, so the page knows the services that speak.</Trans>
            </p>
          ) : null}
          {targets.map((target) => (
            <TextField
              key={target}
              label={targetLabel(target)}
              value={voices[target] ?? ''}
              onChange={(value) => setVoices((before) => ({ ...before, [target]: value }))}
              hint={<Trans>The service&apos;s own name for the voice. Empty for none.</Trans>}
            />
          ))}
          {tried && voicesError !== null ? (
            <p role="alert" className="text-sm text-bad">
              {voicesError}
            </p>
          ) : null}
        </fieldset>
        {alias !== null && alias.voices.some((voice) => Object.keys(voice.languages).length > 0) ? (
          <p className="text-sm text-text-2">
            <Trans>Voices for each language stay as the settings file has them.</Trans>
          </p>
        ) : null}
        <div className="flex flex-wrap items-center justify-between gap-2">
          {alias !== null ? (
            <div className="flex flex-col gap-1">
              <Button
                variant="danger"
                isDisabled={usedBy.length > 0}
                onPress={() => {
                  onChange([{ op: 'remove_alias', name: alias.name }]);
                  onClose();
                }}
              >
                <Trans>Remove</Trans>
              </Button>
              {usedBy.length > 0 ? (
                <p className="text-sm text-text-2">
                  <Trans>
                    It is the default of{' '}
                    {usedBy.map((route) => route.display_name ?? route.name).join(', ')}. Change
                    that first.
                  </Trans>
                </p>
              ) : null}
            </div>
          ) : (
            <span />
          )}
          <div className="flex gap-2">
            <Button variant="quiet" onPress={onClose}>
              <Trans>Cancel</Trans>
            </Button>
            <Button variant="primary" type="submit">
              <Trans>Done</Trans>
            </Button>
          </div>
        </div>
      </form>
    </Dialog>
  );
}

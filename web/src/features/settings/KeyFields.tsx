/**
 * A key, as the page takes it: pasted, to be kept in the secrets file next
 * to the settings file, or read from an environment variable the gateway
 * has. A pasted key is never shown again; the page knows it by its name and
 * its last four characters. Either can be tested first, with a call that
 * costs nothing.
 */
import { Plural, Trans, useLingui } from '@lingui/react/macro';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { CircleCheck, CircleHelp, CircleX, Eye, EyeOff } from 'lucide-react';
import { useState } from 'react';
import {
  type KeyBody,
  type KeyModels,
  type KeyTested,
  type KeyToTest,
  servicesQuery,
  testKey,
} from '../../api/admin';
import { moment } from '../../i18n/format';
import { Badge } from '../../ui/Badge';
import { Button } from '../../ui/Button';
import { TextField } from '../../ui/Field';
import { IconButton } from '../../ui/IconButton';
import { SegmentedControl } from '../../ui/SegmentedControl';

/** A key being entered. */
export interface KeyDraft {
  source: 'paste' | 'env';
  /** The pasted key. */
  value: string;
  /** Its name in the secrets file, or the environment variable. */
  name: string;
}

/** A name a key may have: letters, digits and `_`, not starting with a digit. */
const KEY_NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;

/**
 * A first name for a key of `service`, such as `GROQ_KEY`, or for a secret
 * that `what` ends the name of, not one of `taken`.
 */
export function suggestedName(service: string, taken: string[], what = 'KEY'): string {
  const base = `${service
    .toUpperCase()
    .replace(/[^A-Z0-9_]/g, '_')
    .replace(/^(\d)/, '_$1')}_${what}`;
  if (!taken.includes(base)) return base;
  let number = 2;
  while (taken.includes(`${base}_${number}`)) number += 1;
  return `${base}_${number}`;
}

/** Whether `draft` is ready to save or test. */
export function isComplete(draft: KeyDraft): boolean {
  return KEY_NAME.test(draft.name) && (draft.source === 'env' || draft.value.trim() !== '');
}

/** The key of `draft`, as the admin API takes it. */
export function keyBody(draft: KeyDraft): KeyBody {
  return draft.source === 'paste'
    ? { new_secret: { name: draft.name, value: draft.value } }
    : { env: draft.name };
}

export function KeyFields({
  draft,
  onChange,
  isPassword = false,
}: {
  draft: KeyDraft;
  onChange: (draft: KeyDraft) => void;
  /** Whether it is the password of a proxy and not a key. */
  isPassword?: boolean;
}) {
  const { t } = useLingui();
  const [shown, setShown] = useState(false);
  const nameIsBad = draft.name !== '' && !KEY_NAME.test(draft.name);
  return (
    <div className="flex flex-col gap-4">
      <SegmentedControl
        label={isPassword ? t`Where the password comes from` : t`Where the key comes from`}
        showLabel
        value={draft.source}
        onChange={(source) => onChange({ ...draft, source })}
        segments={[
          { id: 'paste', label: t`Paste it here` },
          { id: 'env', label: t`Environment variable` },
        ]}
      />
      {draft.source === 'paste' ? (
        <>
          <TextField
            label={isPassword ? t`Password` : t`Key`}
            type={shown ? 'text' : 'password'}
            autoComplete="off"
            spellCheck="false"
            value={draft.value}
            onChange={(value) => onChange({ ...draft, value })}
            hint={
              <Trans>
                Kept in secrets.toml next to the settings file, readable by you only. The page never
                shows it again.
              </Trans>
            }
            trailing={
              <IconButton
                label={
                  isPassword
                    ? shown
                      ? t`Hide the password`
                      : t`Show the password`
                    : shown
                      ? t`Hide the key`
                      : t`Show the key`
                }
                onPress={() => setShown(!shown)}
                className="size-9 border-transparent"
              >
                {shown ? (
                  <EyeOff aria-hidden="true" className="size-4" />
                ) : (
                  <Eye aria-hidden="true" className="size-4" />
                )}
              </IconButton>
            }
          />
          <TextField
            label={t`Name it`}
            value={draft.name}
            onChange={(name) => onChange({ ...draft, name })}
            isInvalid={nameIsBad}
            errorMessage={t`Use letters, digits and _, not starting with a digit.`}
            hint={<Trans>The settings file names it secret:{draft.name || 'NAME'}.</Trans>}
          />
        </>
      ) : (
        <TextField
          label={t`Variable`}
          value={draft.name}
          onChange={(name) => onChange({ ...draft, name })}
          isInvalid={nameIsBad}
          errorMessage={t`Use letters, digits and _, not starting with a digit.`}
          hint={
            <Trans>
              The gateway reads it from its environment. Set it where the gateway starts.
            </Trans>
          }
        />
      )}
    </div>
  );
}

/** Tests a key and shows what the test found. */
export function KeyTest({
  toTest,
  label,
}: {
  /** The key to test, or `null` while it is not complete. */
  toTest: KeyToTest | null;
  label?: React.ReactNode;
}) {
  const client = useQueryClient();
  const test = useMutation({
    mutationFn: testKey,
    // A saved key keeps its test and the models it may use: show them.
    onSuccess: (_, tested) => {
      if ('service' in tested) void client.invalidateQueries({ queryKey: servicesQuery.queryKey });
    },
  });
  return (
    <div className="flex flex-wrap items-center gap-3">
      <Button
        isDisabled={toTest === null || test.isPending}
        onPress={() => {
          if (toTest) test.mutate(toTest);
        }}
      >
        {label ?? <Trans>Test the key</Trans>}
      </Button>
      {test.data ? <TestResult tested={test.data} /> : null}
      {test.data?.result === 'works' && toTest && !('service' in toTest) ? (
        <KeyModelList models={test.data.models ?? null} />
      ) : null}
      {test.error ? (
        <Badge tone="bad">
          <CircleX aria-hidden="true" className="size-3.5" />
          {test.error.message}
        </Badge>
      ) : null}
    </div>
  );
}

/** The most models a key's list shows before it says how many more. */
const SHOWN_MODELS = 12;

/**
 * The models a key may use, as its last test found them; when the test
 * read no list, says so.
 */
export function KeyModelList({ models }: { models: KeyModels | null }) {
  const { t } = useLingui();
  if (models === null) {
    return (
      <p className="w-full text-sm text-text-2">
        <Trans>Its list of models could not be read. Test it again to see them.</Trans>
      </p>
    );
  }
  if (models.models.length === 0) {
    return (
      <p className="w-full text-sm text-text-2">
        <Trans>Its service listed no model this gateway can use with it.</Trans>
      </p>
    );
  }
  const shown = models.models.slice(0, SHOWN_MODELS);
  const more = models.models.length - shown.length;
  return (
    <div className="flex w-full flex-col gap-1">
      <p className="text-sm font-semibold">
        {models.per_key ? <Trans>This key can use</Trans> : <Trans>Its service lists</Trans>}
      </p>
      <ul className="m-0 flex list-none flex-wrap gap-2 p-0">
        {shown.map((model) => (
          <li key={`${model.side ?? ''}:${model.id}`}>
            <code className="rounded-lg bg-panel px-2 py-1 text-sm">{model.id}</code>
            {model.voices.length > 0 ? (
              <span className="ms-1 text-sm text-text-2">
                <Plural value={model.voices.length} one="# voice" other="# voices" />
              </span>
            ) : null}
          </li>
        ))}
        {more > 0 ? <li className="text-sm text-text-2">{t`and ${more} more`}</li> : null}
      </ul>
      {models.per_key ? null : (
        <p className="text-sm text-text-2">
          <Trans>
            This service lists the same models for every key, so the list does not show whether this
            key has quota left today.
          </Trans>
        </p>
      )}
    </div>
  );
}

/** What a test found, in a few words. */
export function TestResult({
  tested,
  withTime = false,
}: {
  tested: Pick<KeyTested, 'result' | 'tested_at'> & { message?: string | null };
  withTime?: boolean;
}) {
  const when = withTime ? ` · ${moment(tested.tested_at)}` : '';
  switch (tested.result) {
    case 'works':
      return (
        <Badge tone="ok">
          <CircleCheck aria-hidden="true" className="size-3.5" />
          <Trans>Works</Trans>
          {when}
        </Badge>
      );
    case 'rejected':
      return (
        <Badge tone="bad" title={tested.message ?? undefined}>
          <CircleX aria-hidden="true" className="size-3.5" />
          <Trans>Rejected</Trans>
          {when}
        </Badge>
      );
    case 'not_offered':
      return (
        <Badge tone="neutral">
          <CircleHelp aria-hidden="true" className="size-3.5" />
          <Trans>This service has no free test</Trans>
        </Badge>
      );
    default:
      return (
        <Badge tone="warn" title={tested.message ?? undefined}>
          <CircleHelp aria-hidden="true" className="size-3.5" />
          <Trans>Could not tell</Trans>
          {when}
        </Badge>
      );
  }
}

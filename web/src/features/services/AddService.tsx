/**
 * Adding a service in three steps: which kind (and its address, for a
 * server of one's own), its key with a free test, and its name. A kind that
 * needs no key, the models on this computer, skips the second. Saving
 * writes it to the settings file and the gateway can call it at once.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { type Kind, kindsQuery } from '../../api/admin';
import { Button } from '../../ui/Button';
import { Dialog } from '../../ui/Dialog';
import { TextField } from '../../ui/Field';
import { Select } from '../../ui/Select';
import {
  KeyFields,
  type KeyDraft,
  KeyTest,
  isComplete,
  keyBody,
  suggestedName,
} from '../settings/KeyFields';
import { Refused, type Settings } from '../settings/useSettings';
import { ProxySelect } from './Proxies';

/** A name a service may have in the file. */
const SERVICE_NAME = /^[A-Za-z0-9_-]{1,64}$/;

/** The first free name for a service of `kind`: `groq`, then `groq_2`. */
function freeName(kind: string, taken: string[]): string {
  if (!taken.includes(kind)) return kind;
  let number = 2;
  while (taken.includes(`${kind}_${number}`)) number += 1;
  return `${kind}_${number}`;
}

/** Whether `text` reads as an address of a server. */
function isAddress(text: string): boolean {
  try {
    const url = new URL(text);
    return (url.protocol === 'http:' || url.protocol === 'https:') && url.host !== '';
  } catch {
    return false;
  }
}

export function AddService({
  taken,
  proxies,
  settings,
  onClose,
}: {
  taken: string[];
  /** The names of the proxies it may be called through. */
  proxies: string[];
  settings: Settings;
  onClose: () => void;
}) {
  const { t } = useLingui();
  const kinds = useQuery(kindsQuery);
  const [step, setStep] = useState<1 | 2 | 3>(1);
  const [kind, setKind] = useState<Kind | null>(null);
  const [baseUrl, setBaseUrl] = useState('');
  const [draft, setDraft] = useState<KeyDraft>({ source: 'paste', value: '', name: '' });
  const [name, setName] = useState('');
  const [displayName, setDisplayName] = useState('');
  const [proxy, setProxy] = useState<string | null>(null);

  const pick = (id: string) => {
    const found = kinds.data?.find((option) => option.kind === id) ?? null;
    setKind(found);
    if (found) {
      const free = freeName(found.kind, taken);
      setName(free);
      setDisplayName(taken.includes(found.kind) ? `${found.name} 2` : found.name);
      setDraft((before) => ({ ...before, name: suggestedName(free, []) }));
    }
  };

  const kindReady = kind !== null && (!kind.needs_base_url || isAddress(baseUrl));
  const keyReady = isComplete(draft);
  const nameReady = SERVICE_NAME.test(name) && !taken.includes(name);
  const base_url = kind?.needs_base_url ? baseUrl.trim() : null;
  const needsKey = kind?.needs_key ?? true;
  const steps = needsKey ? 3 : 2;
  const place = !needsKey && step === 3 ? 2 : step;

  return (
    <Dialog title={<Trans>Add a service</Trans>} isOpen onOpenChange={onClose}>
      <p className="text-sm font-semibold text-text-2">
        <Trans>
          Step {place} of {steps}
        </Trans>
      </p>
      {step === 1 ? (
        <div className="flex flex-col gap-4">
          <Select
            label={t`Which service`}
            value={kind?.kind ?? null}
            onChange={pick}
            placeholder={t`Choose one`}
            options={(kinds.data ?? []).map((option) => ({
              id: option.kind,
              label: option.name,
              detail: sides(option, t),
            }))}
          />
          {kind?.needs_base_url ? (
            <TextField
              label={t`Address of the server`}
              value={baseUrl}
              onChange={setBaseUrl}
              placeholder="http://127.0.0.1:8000/v1"
              isInvalid={baseUrl !== '' && !isAddress(baseUrl)}
              errorMessage={t`Start with http:// or https://, then the host.`}
              hint={<Trans>The part before /audio, such as https://api.example.com/v1.</Trans>}
            />
          ) : null}
        </div>
      ) : null}
      {step === 2 && kind ? (
        <div className="flex flex-col gap-4">
          <KeyFields draft={draft} onChange={setDraft} />
          {proxies.length > 0 ? (
            <ProxySelect
              label={t`Call it`}
              value={proxy}
              onChange={setProxy}
              proxies={proxies}
              usual={t`As every other service`}
            />
          ) : null}
          <KeyTest
            toTest={keyReady ? { kind: kind.kind, base_url, key: keyBody(draft), proxy } : null}
          />
        </div>
      ) : null}
      {step === 3 ? (
        <div className="flex flex-col gap-4">
          <TextField label={t`Name on this page`} value={displayName} onChange={setDisplayName} />
          <TextField
            label={t`Name in the settings file`}
            value={name}
            onChange={setName}
            isInvalid={name !== '' && !nameReady}
            errorMessage={
              taken.includes(name)
                ? t`Another service has this name.`
                : t`Use letters, digits, _ and -.`
            }
            hint={<Trans>Routes and apps name it this way, as in {name || 'groq'}/model.</Trans>}
          />
        </div>
      ) : null}
      <Refused settings={settings} />
      <div className="flex justify-between gap-2">
        {step > 1 ? (
          <Button variant="quiet" onPress={() => setStep(needsKey && step === 3 ? 2 : 1)}>
            <Trans>Back</Trans>
          </Button>
        ) : (
          <Button variant="quiet" onPress={onClose}>
            <Trans>Cancel</Trans>
          </Button>
        )}
        {step < 3 ? (
          <Button
            variant="primary"
            isDisabled={step === 1 ? !kindReady : !keyReady}
            onPress={() => setStep(needsKey && step === 1 ? 2 : 3)}
          >
            <Trans>Next</Trans>
          </Button>
        ) : (
          <Button
            variant="primary"
            isDisabled={!nameReady || kind === null || settings.busy}
            onPress={() => {
              if (!kind) return;
              void settings
                .save([
                  {
                    op: 'add_service',
                    name,
                    kind: kind.kind,
                    base_url,
                    display_name: displayName.trim() === '' ? null : displayName.trim(),
                    key: needsKey ? keyBody(draft) : null,
                  },
                  ...(proxy === null || !needsKey
                    ? []
                    : [{ op: 'service_proxy' as const, service: name, proxy }]),
                ])
                .then((saved) => {
                  if (saved) onClose();
                });
            }}
          >
            <Trans>Add the service</Trans>
          </Button>
        )}
      </div>
    </Dialog>
  );
}

/** What a kind does, in words. */
function sides(kind: Kind, t: ReturnType<typeof useLingui>['t']): string {
  if (kind.stt && kind.tts) return t`Speech to text and text to speech`;
  return kind.stt ? t`Speech to text` : t`Text to speech`;
}

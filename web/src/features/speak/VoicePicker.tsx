/**
 * The voice of one choice: a list of the voices the model's services offer,
 * or a box to type one when no service lists its voices.
 */
import { useEffect } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { useVoices } from '../../api/queries';
import { serviceName, splitTarget } from '../../api/names';
import { TextField } from '../../ui/Field';
import { Select, type SelectOption } from '../../ui/Select';
import { Skeleton } from '../../ui/Skeleton';

const LANGUAGE_NAMES: Record<string, string> = { en: 'English', hi: 'Hindi', gu: 'Gujarati' };

export function VoicePicker({
  model,
  value,
  onChange,
}: {
  model: string | null;
  value: string;
  onChange: (voice: string) => void;
}) {
  const { t } = useLingui();
  const voices = useVoices(model);
  const options: SelectOption[] = [];
  const seen = new Set<string>();
  for (const group of voices.data ?? []) {
    const { entry } = splitTarget(group.target);
    for (const voice of group.voices) {
      if (seen.has(voice.id)) continue;
      seen.add(voice.id);
      const languages = voice.languages.map((code) => LANGUAGE_NAMES[code] ?? code).join(', ');
      options.push({
        id: voice.id,
        label: voice.name,
        detail: languages ? `${serviceName(entry)} · ${languages}` : serviceName(entry),
      });
    }
  }
  const first = options[0]?.id;
  useEffect(() => {
    if (first !== undefined && !options.some((option) => option.id === value)) {
      onChange(first);
    }
    // Only when the list changes: picking another voice must not reset it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [first, model]);

  if (voices.isPending && model !== null) {
    return (
      <div aria-busy="true" aria-label={t`Loading voices`} className="flex flex-col gap-1.5">
        <Skeleton className="h-5 w-16" />
        <Skeleton className="h-11.5 w-full" />
      </div>
    );
  }
  if (options.length === 0) {
    return (
      <TextField
        label={t`Voice`}
        value={value}
        onChange={onChange}
        isRequired
        hint={<Trans>This service lists no voices. Type the name of a voice it has.</Trans>}
        errorMessage={t`Type a voice name.`}
      />
    );
  }
  return <Select label={t`Voice`} options={options} value={value} onChange={onChange} />;
}

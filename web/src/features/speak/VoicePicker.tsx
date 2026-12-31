/**
 * The voice of one choice: the voice names of the settings file first, then
 * the voices the model's services offer with their languages, or a box to
 * type one when there are none. It starts on the route's own voice, the one
 * an app gets that names none, or else on the first of the list.
 */
import { useEffect } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { Link } from '@tanstack/react-router';
import { clonedVoicesQuery, routesQuery, useSignedIn, voicesQuery } from '../../api/admin';
import { useVoices } from '../../api/queries';
import { languageName } from '../../i18n/format';
import { serviceName, splitTarget } from '../../api/names';
import { TextField } from '../../ui/Field';
import { Select, type SelectOption } from '../../ui/Select';
import { Skeleton } from '../../ui/Skeleton';
import { average, useRatings } from './ratings';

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
  const signedIn = useSignedIn();
  const settings = useQuery({ ...voicesQuery, enabled: signedIn });
  const routes = useQuery({ ...routesQuery, enabled: signedIn });
  const cloned = useQuery({ ...clonedVoicesQuery, enabled: signedIn });
  const clones = cloned.data?.services.some((service) => service.model === model) ?? false;
  const route = routes.data?.find((found) => found.name === model);
  /** Whether the model may still turn out to be a route with a voice of its own. */
  const waits = !route && routes.isFetching;
  const own = route?.default_voice ?? null;
  const rated = useRatings();
  /** `detail` with the average rating of `voice`, when it has one. */
  const withRating = (voice: string, detail: string) => {
    const found = model === null ? null : average(rated, model, voice);
    if (found === null) return detail;
    const stars = found.stars.toFixed(1);
    const note =
      found.count === 1
        ? t`rated ${stars} of 5 once`
        : t`rated ${stars} of 5, ${found.count} times`;
    return detail ? `${detail} · ${note}` : note;
  };
  const options: SelectOption[] = [];
  const seen = new Set<string>();
  for (const name of voices.data?.aliases ?? []) {
    seen.add(name);
    const alias = settings.data?.aliases.find((found) => found.name === name);
    options.push({
      id: name,
      label: alias?.display_name ?? name,
      detail: withRating(name, t`Voice name, a voice on each service`),
      group: t`Voice names`,
    });
  }
  for (const group of voices.data?.groups ?? []) {
    const { entry } = splitTarget(group.target);
    for (const voice of group.voices) {
      if (seen.has(voice.id)) continue;
      seen.add(voice.id);
      const languages = voice.languages.map(languageName).join(', ');
      options.push({
        id: voice.id,
        label: voice.name,
        detail: withRating(
          voice.id,
          languages ? `${serviceName(entry)} · ${languages}` : serviceName(entry),
        ),
        group:
          seen.size > 0 && (voices.data?.aliases.length ?? 0) > 0 ? serviceName(entry) : undefined,
      });
    }
  }
  // A service need not list every voice it takes.
  if (own !== null && options.length > 0 && !seen.has(own)) {
    options.unshift({ id: own, label: own, detail: withRating(own, t`The voice of this route`) });
  }
  const first = voices.isPending || waits ? undefined : (own ?? options[0]?.id);
  useEffect(() => {
    if (first === undefined) return;
    // In a box to type in, whatever was typed stays.
    const fits =
      options.length > 0 ? options.some((option) => option.id === value) : value.trim() !== '';
    if (!fits) onChange(first);
    // Only when the list changes: picking another voice must not reset it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [first, model]);

  if ((voices.isPending || waits) && model !== null) {
    return (
      <div aria-busy="true" aria-label={t`Loading voices`} className="flex flex-col gap-1.5">
        <Skeleton className="h-5 w-16" />
        <Skeleton className="h-11.5 w-full" />
      </div>
    );
  }
  if (options.length === 0 && clones) {
    return (
      <div className="flex flex-col gap-1.5">
        <span className="font-semibold">
          <Trans>Voice</Trans>
        </span>
        <p className="text-text-2">
          <Trans>
            This model speaks only with cloned voices, and there is none yet.{' '}
            <Link to="/voices" className="font-semibold underline underline-offset-3">
              Clone one
            </Link>{' '}
            first.
          </Trans>
        </p>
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

/**
 * Listen: record or choose a clip and get the words back, or speak and see
 * them come, from one route or from up to three services side by side, with
 * the word error rate against what was really said.
 */
import { useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { AudioLines, FileText, Mic, Plus, X } from 'lucide-react';
import { Form, Radio, RadioGroup, Label } from 'react-aria-components';
import { useQuery } from '@tanstack/react-query';
import { routesQuery, servicesQuery, useSignedIn } from '../../api/admin';
import type { TranscriptionRequest } from '../../api/gateway';
import { useModels } from '../../api/queries';
import { useTitle } from '../../app/useTitle';
import { listed } from '../../i18n/format';
import { Button } from '../../ui/Button';
import { Disclosure } from '../../ui/Disclosure';
import { EmptyState } from '../../ui/EmptyState';
import { TextField } from '../../ui/Field';
import { IconButton } from '../../ui/IconButton';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { SegmentedControl } from '../../ui/SegmentedControl';
import { Select } from '../../ui/Select';
import { Skeleton } from '../../ui/Skeleton';
import { Spinner } from '../../ui/Spinner';
import { Switch } from '../../ui/Switch';
import { Player } from '../shared/Player';
import { RequestError } from '../shared/RequestError';
import { languageOptions } from '../shared/languageOptions';
import { defaultModel, modelOptions } from '../shared/modelOptions';
import { ClipPicker, type Clip } from './ClipPicker';
import { ListenResult } from './ListenResult';
import { LiveMicrophone } from './LiveMicrophone';
import { LiveResult } from './LiveResult';
import { hearsLive, takesClips, timingsOf } from './abilities';
import { useListenRun } from './useListenRun';
import { useLiveRun } from './useLiveRun';

const MAX_CHOICES = 3;

export function ListenPage() {
  const { t, i18n } = useLingui();
  useTitle(t`Listen`);
  const models = useModels('stt');
  const [way, setWay] = useState<'clip' | 'live'>('clip');
  const [clip, setClip] = useState<Clip | null>(null);
  const [languageMode, setLanguageMode] = useState<'find' | 'choose'>('find');
  const [language, setLanguage] = useState('en');
  const [prompt, setPrompt] = useState('');
  const [timings, setTimings] = useState(false);
  const [compare, setCompare] = useState(false);
  const [choices, setChoices] = useState<{ id: number; model: string | null }[]>([
    { id: 1, model: null },
  ]);
  const [reference, setReference] = useState('');
  const [needsClip, setNeedsClip] = useState(false);
  const { run, start } = useListenRun();
  const live = useLiveRun();
  const signedIn = useSignedIn();
  const routes = useQuery({ ...routesQuery, enabled: signedIn });
  const services = useQuery({ ...servicesQuery, enabled: signedIn });

  const isLive = way === 'live';
  const fits = isLive ? hearsLive : takesClips;
  const offered = models.data?.filter((model) => fits(model.id, routes.data, services.data));
  const fallback = offered ? defaultModel(offered) : null;

  const shown = (compare ? choices : choices.slice(0, 1)).map((choice) => ({
    ...choice,
    // A choice made for the other way may not be offered here.
    model: offered?.some((model) => model.id === choice.model) ? choice.model : fallback,
  }));
  const ready = clip !== null && shown.every((choice) => choice.model);
  const pending = run?.states.some((state) => state.status === 'pending') ?? false;

  const pick = (next: Clip) => {
    setClip(next);
    setNeedsClip(false);
    if (next.sample) {
      setReference(next.sample.said);
      setLanguageMode('choose');
      setLanguage(next.sample.language);
    }
  };

  const spoken = {
    language: languageMode === 'choose' ? language : undefined,
    prompt: prompt.trim() || undefined,
  };

  const timingsFor = (model: string | null) =>
    timingsOf(model ?? '', spoken.language, routes.data, services.data);
  const withoutWords = shown.filter((choice) => timingsFor(choice.model)?.words === 'none');
  const neverWords = withoutWords.length === shown.length;

  const submit = () => {
    if (isLive) return;
    if (clip === null) {
      setNeedsClip(true);
      return;
    }
    if (!ready) return;
    const fileName = clip.name.includes('.') ? clip.name : 'recording.wav';
    const requests = shown.map((choice): TranscriptionRequest => {
      const known = timingsFor(choice.model);
      return {
        model: choice.model ?? '',
        file: clip.blob,
        fileName,
        ...spoken,
        words: timings && known?.words !== 'none',
        gives: known && { segments: known.segments, words: known.words === 'all' },
      };
    });
    start(requests);
  };

  return (
    <>
      <Header />
      <Form
        className="flex flex-col gap-6"
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <Panel aria-labelledby="listen-clip" className="area-listen">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 id="listen-clip" className="m-0 text-xl">
              {isLive ? <Trans>Live</Trans> : <Trans>The recording</Trans>}
            </h2>
            <SegmentedControl
              label={t`What to listen to`}
              value={way}
              onChange={(next) => {
                live.finish();
                setWay(next);
              }}
              segments={[
                {
                  id: 'clip',
                  label: t`A recording`,
                  icon: <FileText aria-hidden="true" className="size-4" />,
                },
                {
                  id: 'live',
                  label: t`Live`,
                  icon: <AudioLines aria-hidden="true" className="size-4" />,
                },
              ]}
            />
          </div>
          {isLive ? (
            <LiveMicrophone
              microphone={live.microphone}
              problem={live.problem}
              isDisabled={!shown.every((choice) => choice.model)}
              onStart={() =>
                void live.start(shown.map(({ model }) => ({ model: model ?? '', ...spoken })))
              }
              onStop={live.finish}
            />
          ) : clip === null ? (
            <ClipPicker onClip={pick} />
          ) : (
            <div className="flex flex-col gap-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <p className="m-0 flex items-center gap-2 font-semibold">
                  <Mic aria-hidden="true" className="size-5 text-(--area-ink)" />
                  {clip.name}
                </p>
                <Button variant="quiet" onPress={() => setClip(null)}>
                  <Trans>Use a different recording</Trans>
                </Button>
              </div>
              <Player
                key={clip.name + String(clip.blob.size)}
                area="listen"
                audio={clip.blob}
                name={clip.name}
                duration={clip.duration}
                fileName={clip.name}
              />
            </div>
          )}
        </Panel>

        <Panel aria-labelledby="listen-how">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 id="listen-how" className="m-0 text-xl">
              {compare ? <Trans>Which services?</Trans> : <Trans>How to listen</Trans>}
            </h2>
            <Switch isSelected={compare} onChange={setCompare}>
              <Trans>Compare services side by side</Trans>
            </Switch>
          </div>
          {models.isPending ? (
            <div aria-busy="true" aria-label={t`Loading routes and services`}>
              <Skeleton className="h-19 w-full tablet:w-1/2" />
            </div>
          ) : models.isError ? (
            <RequestError error={models.error} />
          ) : !offered?.length ? (
            <NothingOffered isLive={isLive} />
          ) : (
            <ul className="m-0 flex list-none flex-col gap-4 p-0">
              {shown.map((choice, index) => (
                <li key={choice.id} className="flex items-end gap-3">
                  <Select
                    className="flex-1 tablet:max-w-md"
                    label={compare ? t`Service or route ${index + 1}` : t`Route or service`}
                    options={modelOptions(offered, i18n)}
                    value={choice.model}
                    onChange={(model) =>
                      setChoices((all) =>
                        all.map((other) => (other.id === choice.id ? { ...other, model } : other)),
                      )
                    }
                  />
                  {compare && shown.length > 1 ? (
                    <IconButton
                      label={t`Remove choice ${index + 1}`}
                      onPress={() =>
                        setChoices((all) => all.filter((other) => other.id !== choice.id))
                      }
                    >
                      <X aria-hidden="true" className="size-5" />
                    </IconButton>
                  ) : null}
                </li>
              ))}
            </ul>
          )}
          {compare && shown.length < MAX_CHOICES && offered?.length ? (
            <div>
              <Button
                variant="quiet"
                onPress={() =>
                  setChoices((all) => [
                    ...all,
                    { id: Math.max(...all.map((choice) => choice.id)) + 1, model: fallback },
                  ])
                }
              >
                <Plus aria-hidden="true" className="size-4" />
                <Trans>Add another</Trans>
              </Button>
            </div>
          ) : null}

          <RadioGroup
            value={languageMode}
            onChange={(value) => setLanguageMode(value as 'find' | 'choose')}
            orientation="horizontal"
            className="flex flex-col gap-2"
          >
            <Label className="font-semibold">
              {isLive ? (
                <Trans>Language you speak</Trans>
              ) : (
                <Trans>Language of the recording</Trans>
              )}
            </Label>
            <div className="flex flex-wrap items-center gap-x-6 gap-y-2">
              <LanguageRadio value="find">
                <Trans>Find it for me</Trans>
              </LanguageRadio>
              <LanguageRadio value="choose">
                <Trans>I'll choose</Trans>
              </LanguageRadio>
            </div>
          </RadioGroup>
          {languageMode === 'choose' ? (
            <Select
              className="tablet:max-w-xs"
              label={t`Language`}
              value={language}
              onChange={setLanguage}
              options={languageOptions(t`Languages of your browser`, t`All languages`)}
            />
          ) : null}

          <Disclosure title={<Trans>More options</Trans>}>
            <div className="flex flex-col gap-4 pb-2">
              <TextField
                label={t`Words to listen for`}
                labelNote={t`(optional)`}
                value={prompt}
                onChange={setPrompt}
                hint={<Trans>Helps the service spell names like Ahmedabad or speakmux.</Trans>}
              />
              {isLive ? null : (
                <div className="flex flex-col gap-1">
                  <Switch
                    isSelected={timings && !neverWords}
                    onChange={setTimings}
                    isDisabled={neverWords}
                  >
                    <Trans>Show when each word was said</Trans>
                  </Switch>
                  {neverWords || (timings && withoutWords.length > 0) ? (
                    <p className="m-0 text-sm text-text-2">
                      <Trans>
                        Only the text comes from{' '}
                        {listed([...new Set(withoutWords.map((choice) => choice.model ?? ''))])},
                        without the time of each word.
                      </Trans>
                    </p>
                  ) : null}
                </div>
              )}
            </div>
          </Disclosure>
        </Panel>

        {isLive ? null : (
          <div className="flex flex-wrap items-center gap-4">
            <Button
              type="submit"
              variant="primary"
              size="big"
              isDisabled={models.isPending}
              isPending={pending}
            >
              {pending ? <Spinner /> : <FileText aria-hidden="true" className="size-5" />}
              {pending ? <Trans>Listening</Trans> : <Trans>Get the words</Trans>}
            </Button>
            <p role="status" className="text-text-2">
              {pending ? <Trans>Asking the gateway…</Trans> : null}
            </p>
            {needsClip ? (
              <p role="alert" className="font-semibold text-bad">
                <Trans>Add a recording first: record, choose a file or pick a sample.</Trans>
              </p>
            ) : null}
          </div>
        )}
      </Form>

      {isLive && live.run ? (
        <Panel aria-label={t`Results`}>
          <div
            className={
              live.run.requests.length > 1 ? 'grid gap-8 desktop:grid-cols-2' : 'flex flex-col'
            }
          >
            {live.run.requests.map((request, index) => (
              <LiveResult
                key={`${live.run?.id}-${index}`}
                request={request}
                words={live.run?.words[index] ?? null}
                showTitle={(live.run?.requests.length ?? 0) > 1}
                reference={reference}
              />
            ))}
          </div>
        </Panel>
      ) : null}

      {!isLive && run ? (
        <Panel aria-label={t`Results`}>
          <div
            className={run.requests.length > 1 ? 'grid gap-8 desktop:grid-cols-2' : 'flex flex-col'}
          >
            {run.requests.map((request, index) => (
              <ListenResult
                key={`${run.id}-${index}`}
                request={request}
                state={run.states[index] ?? { status: 'pending' }}
                showTitle={run.requests.length > 1}
                reference={reference}
              />
            ))}
          </div>
        </Panel>
      ) : null}

      <Panel className="py-3 tablet:py-3">
        <Disclosure title={<Trans>Check how accurate it was</Trans>}>
          <TextField
            label={t`What was really said`}
            multiline
            rows={2}
            value={reference}
            onChange={setReference}
            hint={
              <Trans>
                Each result then shows its word error rate: the share of words that differ, after
                case and punctuation are set aside. Lower is better.
              </Trans>
            }
          />
        </Disclosure>
      </Panel>
    </>
  );
}

function NothingOffered({ isLive }: { isLive: boolean }) {
  return isLive ? (
    <EmptyState title={<Trans>No service here hears live speech</Trans>}>
      <Trans>Deepgram, Gemini and Gnani do. Add one of them on Services.</Trans>
    </EmptyState>
  ) : (
    <EmptyState title={<Trans>No speech-to-text service is set up yet</Trans>}>
      <Trans>Add one to the settings file of the gateway, then open this page again.</Trans>
    </EmptyState>
  );
}

function LanguageRadio({ value, children }: { value: string; children: React.ReactNode }) {
  return (
    <Radio value={value} className="group inline-flex min-h-11 cursor-pointer items-center gap-2.5">
      <span
        aria-hidden="true"
        className="grid size-5 place-items-center rounded-full border-2 border-field-border group-data-[selected]:border-(--sm-primary-to) group-data-[focus-visible]:outline-3 group-data-[focus-visible]:outline-offset-2 group-data-[focus-visible]:outline-focus"
      >
        <span className="size-2.5 scale-0 rounded-full bg-(--sm-primary-to) transition-transform group-data-[selected]:scale-100" />
      </span>
      {children}
    </Radio>
  );
}

function Header() {
  return (
    <PageHeader area="listen" icon={<Mic className="size-7" />} title={<Trans>Listen</Trans>}>
      <Trans>Speak or add a recording, and get the words back as text.</Trans>
    </PageHeader>
  );
}

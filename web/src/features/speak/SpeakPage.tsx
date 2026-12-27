/**
 * Speak: type text and hear it, from one route or from up to three
 * services side by side. Everything goes through the gateway's public API,
 * as an app's request would.
 */
import { useId, useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { Plus, Volume2, X } from 'lucide-react';
import { useQuery } from '@tanstack/react-query';
import { Form } from 'react-aria-components';
import { routesQuery, servicesQuery, useSignedIn } from '../../api/admin';
import type { SpeechRequest } from '../../api/gateway';
import { useModels } from '../../api/queries';
import { useTitle } from '../../app/useTitle';
import { canPlayLive } from '../../audio/live';
import { count } from '../../i18n/format';
import { languageOfText } from '../../i18n/script';
import { Button } from '../../ui/Button';
import { EmptyState } from '../../ui/EmptyState';
import { TextField } from '../../ui/Field';
import { IconButton } from '../../ui/IconButton';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { Select } from '../../ui/Select';
import { Skeleton } from '../../ui/Skeleton';
import { Spinner } from '../../ui/Spinner';
import { Switch } from '../../ui/Switch';
import { RequestError } from '../shared/RequestError';
import { defaultModel, modelOptions } from '../shared/modelOptions';
import { SAMPLES } from './samples';
import { SpeakOptions, DEFAULT_OPTIONS, type Options } from './SpeakOptions';
import { sharedFormats } from './formats';
import { SpeakResult } from './SpeakResult';
import { useSpeakRun } from './useSpeakRun';
import { VoicePicker } from './VoicePicker';

interface Choice {
  id: number;
  model: string | null;
  voice: string;
}

const MAX_CHOICES = 3;

export function SpeakPage() {
  const { t, i18n } = useLingui();
  useTitle(t`Speak`);
  const models = useModels('tts');
  const [text, setText] = useState(SAMPLES[0]?.text ?? '');
  const [compare, setCompare] = useState(false);
  const [choices, setChoices] = useState<Choice[]>([{ id: 1, model: null, voice: '' }]);
  const [options, setOptions] = useState<Options>(DEFAULT_OPTIONS);
  const { run, start } = useSpeakRun();
  const textLang = options.language || languageOfText(text) || undefined;
  const statusId = useId();

  const fallback = models.data ? defaultModel(models.data) : null;

  const shown = (compare ? choices : choices.slice(0, 1)).map((choice) => ({
    ...choice,
    model: choice.model ?? fallback,
  }));
  const signedIn = useSignedIn();
  const routes = useQuery({ ...routesQuery, enabled: signedIn });
  const services = useQuery({ ...servicesQuery, enabled: signedIn });
  const formats = sharedFormats(
    shown.flatMap((choice) => (choice.model ? [choice.model] : [])),
    routes.data,
    services.data,
  );
  const format = formats === null || formats.includes(options.format) ? options.format : 'wav';
  const ready = text.trim() !== '' && shown.every((choice) => choice.model && choice.voice.trim());
  const canStream = !compare && format === 'wav' && canPlayLive();
  const pending = run?.states.some((state) => state.status === 'pending') ?? false;

  const arriving = run?.states.some((state) => state.status === 'arriving') ?? false;

  const submit = () => {
    if (!ready) return;
    const requests: SpeechRequest[] = shown.map((choice) => ({
      model: choice.model ?? '',
      voice: choice.voice.trim(),
      input: text,
      format,
      speed: options.speed,
      instructions: options.instructions.trim() || undefined,
      language: options.language || undefined,
    }));
    start(requests, canStream && options.asItArrives);
  };

  const update = (id: number, change: Partial<Choice>) =>
    setChoices((all) =>
      all.map((choice) => (choice.id === id ? { ...choice, ...change } : choice)),
    );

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
        <Panel aria-labelledby="speak-text">
          <h2 id="speak-text" className="m-0 text-xl">
            <Trans>What should it say?</Trans>
          </h2>
          <TextField
            label={<span className="sr-only">{t`Text to speak`}</span>}
            multiline
            rows={4}
            value={text}
            onChange={setText}
            inputLang={textLang}
            isRequired
            errorMessage={t`Type something to speak.`}
          />
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-sm text-text-2">
              <Trans>Try an example:</Trans>
            </span>
            {SAMPLES.map((sample) => (
              <Button
                key={sample.id}
                className="min-h-11 px-3 text-sm"
                onPress={() => setText(sample.text)}
              >
                {i18n._(sample.label)}
              </Button>
            ))}
            <span className="ms-auto text-sm text-text-2" aria-live="polite">
              <Trans>{count([...text].length)} characters</Trans>
            </span>
          </div>
        </Panel>

        <Panel aria-labelledby="speak-voice">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 id="speak-voice" className="m-0 text-xl">
              {compare ? <Trans>Which services?</Trans> : <Trans>Which voice?</Trans>}
            </h2>
            <Switch isSelected={compare} onChange={setCompare}>
              <Trans>Compare services side by side</Trans>
            </Switch>
          </div>
          {models.isPending ? (
            <div
              aria-busy="true"
              aria-label={t`Loading routes and services`}
              className="grid gap-4 tablet:grid-cols-2"
            >
              <Skeleton className="h-19 w-full" />
              <Skeleton className="h-19 w-full" />
            </div>
          ) : models.isError ? (
            <RequestError error={models.error} />
          ) : models.data.length === 0 ? (
            <EmptyState title={<Trans>No voice is set up yet</Trans>}>
              <Trans>
                Add a text-to-speech service to the settings file of the gateway, then open this
                page again.
              </Trans>
            </EmptyState>
          ) : (
            <ul className="m-0 flex list-none flex-col gap-4 p-0">
              {shown.map((choice, index) => (
                <li
                  key={choice.id}
                  className="grid items-start gap-4 rounded-2xl tablet:grid-cols-[1fr_1fr_auto]"
                  aria-label={compare ? t`Choice ${index + 1}` : undefined}
                >
                  <Select
                    label={compare ? t`Service or route ${index + 1}` : t`Route or service`}
                    options={modelOptions(models.data, i18n)}
                    value={choice.model}
                    onChange={(model) => update(choice.id, { model, voice: '' })}
                  />
                  <VoicePicker
                    model={choice.model}
                    value={choice.voice}
                    onChange={(voice) => update(choice.id, { voice })}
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
                  ) : (
                    <span className="hidden tablet:block tablet:w-11" />
                  )}
                </li>
              ))}
            </ul>
          )}
          {compare && shown.length < MAX_CHOICES && models.data && models.data.length > 0 ? (
            <div>
              <Button
                variant="quiet"
                onPress={() =>
                  setChoices((all) => [
                    ...all,
                    {
                      id: Math.max(...all.map((choice) => choice.id)) + 1,
                      model: fallback,
                      voice: '',
                    },
                  ])
                }
              >
                <Plus aria-hidden="true" className="size-4" />
                <Trans>Add another</Trans>
              </Button>
            </div>
          ) : null}
          {compare ? (
            <p className="text-sm text-text-2">
              <Trans>
                Each one is asked once, side by side, so you hear what each really sounds like.
              </Trans>
            </p>
          ) : null}
        </Panel>

        <SpeakOptions
          value={{ ...options, format }}
          formats={formats}
          canStream={canStream}
          onChange={setOptions}
        />

        <div className="flex flex-wrap items-center gap-4">
          <Button
            type="submit"
            variant="primary"
            size="big"
            isDisabled={models.isPending}
            isPending={pending}
          >
            {pending ? <Spinner /> : <Volume2 aria-hidden="true" className="size-5" />}
            {pending ? <Trans>Speaking</Trans> : <Trans>Speak it</Trans>}
          </Button>
          <p id={statusId} role="status" className="text-text-2">
            {pending ? (
              <Trans>Asking the gateway…</Trans>
            ) : arriving ? (
              <Trans>Playing as it arrives…</Trans>
            ) : null}
          </p>
        </div>
      </Form>

      {run ? (
        <Panel aria-label={t`Results`} className={run.requests.length > 1 ? 'gap-8' : undefined}>
          {run.requests.length > 1 ? (
            <div className="grid gap-8 desktop:grid-cols-2">
              {run.requests.map((request, index) => (
                <SpeakResult
                  key={`${run.id}-${index}`}
                  request={request}
                  state={run.states[index] ?? { status: 'pending' }}
                  showTitle
                />
              ))}
            </div>
          ) : (
            run.requests.map((request, index) => (
              <SpeakResult
                key={`${run.id}-${index}`}
                request={request}
                state={run.states[index] ?? { status: 'pending' }}
                showTitle={false}
              />
            ))
          )}
        </Panel>
      ) : null}
    </>
  );
}

function Header() {
  return (
    <PageHeader area="speak" icon={<Volume2 className="size-7" />} title={<Trans>Speak</Trans>}>
      <Trans>
        Type something and hear it. A route picks the service for you and switches to a backup if
        the first one is busy.
      </Trans>
    </PageHeader>
  );
}

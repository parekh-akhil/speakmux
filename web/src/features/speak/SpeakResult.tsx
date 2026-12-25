/** One result of Speak: the player, what happened, and how to do it from an app. */
import { useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { VolumeX } from 'lucide-react';
import type { SpeechRequest } from '../../api/gateway';
import { serviceName } from '../../api/names';
import { languageName, took } from '../../i18n/format';
import { CodeBlock } from '../../ui/CodeBlock';
import { Disclosure } from '../../ui/Disclosure';
import { Skeleton } from '../../ui/Skeleton';
import { ServiceBadge } from '../../ui/ServiceBadge';
import { IconButton } from '../../ui/IconButton';
import { Waveform } from '../../ui/Waveform';
import { Player } from '../shared/Player';
import { RequestError } from '../shared/RequestError';
import { CostLine } from '../shared/CostLine';
import { WhatHappened } from '../shared/WhatHappened';
import { RateResult } from './RateResult';
import { speechSnippet } from './snippet';
import type { RunState } from './useSpeakRun';

const EXTENSIONS: Record<string, string> = {
  pcm: 'pcm',
  mp3: 'mp3',
  flac: 'flac',
  ogg: 'ogg',
  opus: 'opus',
};

export function SpeakResult({
  request,
  state,
  showTitle,
}: {
  request: SpeechRequest;
  state: RunState;
  showTitle: boolean;
}) {
  const { t } = useLingui();
  const title = (
    <div className="flex items-center gap-3">
      <ServiceBadge entry={request.model} />
      <div className="flex min-w-0 flex-col">
        <h3 className="m-0 truncate text-lg">{request.model}</h3>
        <span className="text-sm text-text-2">
          <Trans>Voice {request.voice}</Trans>
        </span>
      </div>
    </div>
  );
  if (state.status === 'pending') {
    return (
      <article
        aria-busy="true"
        aria-label={t`Speaking with ${request.model}`}
        className="flex flex-col gap-4"
      >
        {showTitle ? title : null}
        <div className="flex items-center gap-3">
          <Skeleton className="size-14 rounded-full" />
          <Skeleton className="h-10 flex-1" />
        </div>
        <Skeleton className="h-5 w-2/3" />
      </article>
    );
  }
  if (state.status === 'error') {
    return (
      <article className="flex flex-col gap-4">
        {showTitle ? title : null}
        <RequestError error={state.error} />
      </article>
    );
  }
  if (state.status === 'arriving') {
    return (
      <article
        aria-busy="true"
        aria-label={t`Speaking with ${request.model}`}
        className="flex flex-col gap-4"
      >
        <Arriving silence={state.silence} />
        <WhatHappened routing={state.routing} />
      </article>
    );
  }
  const { result, duration, timing } = state;
  const answered = result.routing.provider ? serviceName(result.routing.provider) : request.model;
  const extension = EXTENSIONS[request.format ?? 'wav'] ?? 'wav';
  return (
    <article className="sm-reveal flex flex-col gap-4">
      {showTitle ? title : null}
      <Player
        area="speak"
        audio={result.audio}
        name={t`speech from ${answered}`}
        duration={duration}
        fileName={`speakmux-${answered.toLowerCase()}.${extension}`}
      />
      {timing ? (
        <p>
          <Trans>
            First sound after {took(timing.first)}, all of it after {took(timing.total)}.
          </Trans>
        </p>
      ) : null}
      {result.routing.latencyMs !== null ? (
        <p className="sr-only">
          <Trans>
            Ready. {answered} answered in {took(result.routing.latencyMs)}.
          </Trans>
        </p>
      ) : null}
      <WhatHappened
        routing={result.routing}
        ignoredNames={{ instructions: t`How to say it`, language: t`Language` }}
      />
      {result.routing.language ? (
        <p className="text-sm text-text-2">
          {request.language ? (
            <Trans>Spoken as {languageName(result.routing.language)}.</Trans>
          ) : (
            <Trans>
              Spoken as {languageName(result.routing.language)}, found from the text or the
              route&apos;s default.
            </Trans>
          )}
        </p>
      ) : null}
      <CostLine cost={result.routing.cost} />
      <RateResult
        asked={request.model}
        voice={request.voice}
        answered={
          result.routing.provider && result.routing.model
            ? `${result.routing.provider}/${result.routing.model}`
            : request.model
        }
      />
      <Disclosure title={<Trans>Use this in your own app</Trans>}>
        <CodeBlock
          label={t`With curl`}
          code={speechSnippet(window.location.origin, request.model, request.voice, request.input)}
        />
      </Disclosure>
    </article>
  );
}

/** Speech that plays while it arrives, with a button that silences it. */
function Arriving({ silence }: { silence: () => void }) {
  const { t } = useLingui();
  const [silent, setSilent] = useState(false);
  return (
    <div className="area-speak flex items-center gap-3">
      <IconButton
        tone="primary"
        label={t`Stop the sound`}
        isDisabled={silent}
        onPress={() => {
          silence();
          setSilent(true);
        }}
        className="size-14"
      >
        <VolumeX aria-hidden="true" className="size-6" />
      </IconButton>
      <Waveform playing={!silent} />
      {silent ? (
        <p className="text-sm text-text-2">
          <Trans>Waiting for the rest of it…</Trans>
        </p>
      ) : null}
    </div>
  );
}

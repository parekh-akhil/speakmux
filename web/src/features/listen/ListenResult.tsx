/** One transcript: the words, the language, copy and download, and what happened. */
import { useEffect, useRef } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { Download } from 'lucide-react';
import type { TranscriptionRequest } from '../../api/gateway';
import { languageCode, serviceName } from '../../api/names';
import { wordErrorRate } from '../../audio/wer';
import { count, languageName, percent, seconds } from '../../i18n/format';
import { CopyButton } from '../../ui/CopyButton';
import { Disclosure } from '../../ui/Disclosure';
import { ServiceBadge } from '../../ui/ServiceBadge';
import { Skeleton } from '../../ui/Skeleton';
import { RequestError } from '../shared/RequestError';
import { CostLine } from '../shared/CostLine';
import { WhatHappened } from '../shared/WhatHappened';
import type { ListenState } from './useListenRun';

export function ListenResult({
  request,
  state,
  showTitle,
  reference,
}: {
  request: TranscriptionRequest;
  state: ListenState;
  showTitle: boolean;
  reference: string;
}) {
  const { t } = useLingui();
  const title = showTitle ? (
    <div className="flex items-center gap-3">
      <ServiceBadge entry={request.model} />
      <h3 className="m-0 truncate text-lg">{request.model}</h3>
    </div>
  ) : null;
  if (state.status === 'pending') {
    return (
      <article
        aria-busy="true"
        aria-label={t`Listening with ${request.model}`}
        className="flex flex-col gap-4"
      >
        {title}
        <Skeleton className="h-7 w-11/12" />
        <Skeleton className="h-7 w-2/3" />
        <Skeleton className="h-5 w-1/2" />
      </article>
    );
  }
  if (state.status === 'error') {
    return (
      <article className="flex flex-col gap-4">
        {title}
        <RequestError error={state.error} />
      </article>
    );
  }
  const { result } = state;
  const lang = languageCode(result.language) ?? request.language ?? undefined;
  const answered = result.routing.provider ? serviceName(result.routing.provider) : request.model;
  const accuracy = reference.trim() ? wordErrorRate(reference, result.text) : null;
  return (
    <article className="sm-reveal flex flex-col gap-4">
      {title}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h3 className="m-0 font-sans text-base font-semibold tracking-normal text-text-2">
          <Trans>The words</Trans>
        </h3>
        <div className="flex flex-wrap gap-2">
          <CopyButton text={result.text} label={t`Copy text`} copiedLabel={t`Text copied`} />
          <TextDownload text={result.text} name={answered} />
        </div>
      </div>
      {result.text ? (
        <p lang={lang} className="m-0 font-heading text-2xl leading-snug">
          {result.text}
        </p>
      ) : (
        <p className="m-0 text-text-2">
          <Trans>The service heard no words in this recording.</Trans>
        </p>
      )}
      <p className="m-0 text-text-2">
        {result.language ? <Trans>Language: {languageName(result.language)}.</Trans> : null}{' '}
        {result.duration !== null ? <Trans>{seconds(result.duration)} of audio.</Trans> : null}
      </p>
      {accuracy && accuracy.rate !== null ? (
        <p className="m-0 font-semibold">
          <Trans>
            Word error rate {percent(accuracy.rate)}: {count(accuracy.errors)} of{' '}
            {count(accuracy.total)} words differ from what was said.
          </Trans>
        </p>
      ) : null}
      {result.words.length > 0 ? (
        <Disclosure title={<Trans>When each word was said</Trans>}>
          <ol className="m-0 flex list-none flex-wrap gap-2 p-0" lang={lang}>
            {result.words.map((word, index) => (
              <li key={index} className="rounded-xl bg-subtle px-2.5 py-1">
                {word.word}{' '}
                <span className="font-mono text-xs text-text-2">{word.start.toFixed(2)}s</span>
              </li>
            ))}
          </ol>
        </Disclosure>
      ) : null}
      <WhatHappened routing={result.routing} />
      <CostLine cost={result.routing.cost} />
    </article>
  );
}

export function TextDownload({ text, name }: { text: string; name: string }) {
  const { t } = useLingui();
  const link = useRef<HTMLAnchorElement>(null);
  useEffect(() => {
    const url = URL.createObjectURL(new Blob([text], { type: 'text/plain;charset=utf-8' }));
    if (link.current) link.current.href = url;
    return () => URL.revokeObjectURL(url);
  }, [text]);
  return (
    <a
      ref={link}
      download={`transcript-${name.toLowerCase()}.txt`}
      className="inline-flex min-h-11 items-center gap-2 rounded-full border border-border bg-panel px-5 font-semibold text-text no-underline hover:bg-hover hover:text-text"
    >
      <Download aria-hidden="true" className="size-4" />
      {t`Download text`}
    </a>
  );
}

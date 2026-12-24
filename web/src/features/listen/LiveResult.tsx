/** What one service has heard so far: settled words, words that may change, time and cost. */
import { Trans, useLingui } from '@lingui/react/macro';
import { languageCode, serviceName } from '../../api/names';
import { isOver, settledText, type LiveRequest, type LiveWords } from '../../api/live';
import { wordErrorRate } from '../../audio/wer';
import { count, percent, seconds, took } from '../../i18n/format';
import { CopyButton } from '../../ui/CopyButton';
import { ServiceBadge } from '../../ui/ServiceBadge';
import { CostLine } from '../shared/CostLine';
import { RequestError } from '../shared/RequestError';
import { WhatHappened } from '../shared/WhatHappened';
import { TextDownload } from './ListenResult';

export function LiveResult({
  request,
  words,
  showTitle,
  reference,
}: {
  request: LiveRequest;
  words: LiveWords | null;
  showTitle: boolean;
  reference: string;
}) {
  const { t } = useLingui();
  const settled = words ? settledText(words) : '';
  const partial = words?.partial.trim() ?? '';
  const over = words !== null && isOver(words);
  const lang = languageCode(words?.language ?? null) ?? request.language ?? undefined;
  const answered = words?.routing?.provider ? serviceName(words.routing.provider) : request.model;
  const accuracy = over && settled && reference.trim() ? wordErrorRate(reference, settled) : null;
  return (
    <article aria-label={t`What ${request.model} hears`} className="flex min-w-0 flex-col gap-4">
      {showTitle ? (
        <div className="flex items-center gap-3">
          <ServiceBadge entry={request.model} />
          <h3 className="m-0 truncate text-lg">{request.model}</h3>
        </div>
      ) : null}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h3 className="m-0 font-sans text-base font-semibold tracking-normal text-text-2">
          <Trans>The words</Trans>
        </h3>
        {over && settled ? (
          <div className="flex flex-wrap gap-2">
            <CopyButton text={settled} label={t`Copy text`} copiedLabel={t`Text copied`} />
            <TextDownload text={settled} name={answered} />
          </div>
        ) : null}
      </div>
      {/* Only the settled words are read out: the others change all the time. */}
      <p lang={lang} className="m-0 min-h-9 font-heading text-2xl leading-snug">
        <span aria-live="polite">{settled}</span>
        {partial ? (
          <span aria-hidden="true" className="text-text-2">
            {settled ? ' ' : ''}
            {partial}
          </span>
        ) : null}
      </p>
      {settled || partial ? null : <Silence words={words} />}
      {words?.status === 'failed' ? <RequestError error={words.error} /> : null}
      {words?.expired ? (
        <p className="m-0 text-text-2">
          <Trans>It ended at the gateway's time limit. Press start to go on.</Trans>
        </p>
      ) : null}
      {words && words.seconds > 0 ? (
        <p className="m-0 text-text-2">
          {words.firstMs !== null ? <Trans>First words after {took(words.firstMs)}.</Trans> : null}{' '}
          <Trans>{seconds(Math.floor(words.seconds))} of audio.</Trans>
        </p>
      ) : null}
      {accuracy && accuracy.rate !== null ? (
        <p className="m-0 font-semibold">
          <Trans>
            Word error rate {percent(accuracy.rate)}: {count(accuracy.errors)} of{' '}
            {count(accuracy.total)} words differ from what was said.
          </Trans>
        </p>
      ) : null}
      {words?.routing && words.status !== 'failed' ? (
        <WhatHappened routing={words.routing} />
      ) : null}
      {words?.rate ? (
        <CostLine
          cost={{ usd: (words.rate.usdPerHour * words.seconds) / 3600, asOf: words.rate.asOf }}
        />
      ) : null}
    </article>
  );
}

/** What to say while there are no words. */
function Silence({ words }: { words: LiveWords | null }) {
  if (words?.status === 'failed') return null;
  return (
    <p className="m-0 text-text-2">
      {words !== null && isOver(words) ? (
        <Trans>The service heard no words.</Trans>
      ) : words === null || words.status === 'opening' ? (
        <Trans>Connecting to the service…</Trans>
      ) : (
        <Trans>Waiting for the first words…</Trans>
      )}
    </p>
  );
}

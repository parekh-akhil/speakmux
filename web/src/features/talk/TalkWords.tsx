/** Both sides of a conversation in words, and what went wrong in it. */
import { useEffect, useRef } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import type { Conversation, Turn } from '../../api/talk';
import { took } from '../../i18n/format';
import { cn } from '../../ui/cn';
import { Notice } from '../../ui/Notice';
import { reasonOf } from '../shared/explain';
import { RequestError } from '../shared/RequestError';

export function TalkWords({ talk }: { talk: Conversation }) {
  const { t, i18n } = useLingui();
  const { turns, missed, firstMs } = talk;
  const end = useRef<HTMLLIElement>(null);
  const said = turns.map((turn) => turn.text).join('');
  // What is said last stays in view.
  useEffect(() => {
    // Newer browsers return a promise here, which is no clean-up.
    void end.current?.scrollIntoView?.({ block: 'nearest' });
  }, [said]);
  return (
    <div className="flex flex-col gap-4">
      {turns.length > 0 ? (
        <ol aria-label={t`What was said`} className="m-0 flex list-none flex-col gap-3 p-0">
          {turns.map((turn, index) => (
            <li
              key={turn.id}
              ref={index === turns.length - 1 ? end : undefined}
              className={cn('flex', turn.who === 'you' ? 'justify-end' : 'justify-start')}
            >
              <Words turn={turn} />
            </li>
          ))}
        </ol>
      ) : null}
      {missed ? (
        <Notice tone="warn" title={<Trans>The agent could not answer that</Trans>}>
          <Trans>The gateway says {i18n._(reasonOf(missed))}. You can go on talking.</Trans>
        </Notice>
      ) : null}
      {talk.expired ? (
        <Notice title={<Trans>The conversation reached its time limit</Trans>}>
          <Trans>Press the button to start another.</Trans>
        </Notice>
      ) : null}
      {talk.status === 'failed' ? <RequestError error={talk.error} /> : null}
      {firstMs !== null ? (
        <p className="m-0 text-sm text-text-2">
          <Trans>The last answer began after {took(firstMs)}.</Trans>
        </p>
      ) : null}
    </div>
  );
}

function Words({ turn }: { turn: Turn }) {
  const isYou = turn.who === 'you';
  return (
    <div
      className={cn(
        'flex max-w-[85%] flex-col gap-0.5 rounded-2xl px-4 py-2.5',
        isYou ? 'bg-subtle' : 'bg-(--area-soft)',
      )}
    >
      <span className="text-sm font-semibold text-(--area-ink)">
        {isYou ? <Trans>You</Trans> : <Trans>Agent</Trans>}
      </span>
      <p aria-live={turn.isWhole ? 'polite' : 'off'} className="m-0 break-words">
        {turn.text || '…'}
      </p>
      {turn.isCut ? (
        <span className="text-sm text-text-2">
          <Trans>You spoke before it was done.</Trans>
        </span>
      ) : null}
    </div>
  );
}

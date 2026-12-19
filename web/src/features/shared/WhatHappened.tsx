/**
 * What happened to a request: each service that was asked, in order, and
 * what it did, in plain words. Built from the routing headers.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { CircleCheck, CircleMinus } from 'lucide-react';
import type { Routing } from '../../api/routing';
import { serviceName, splitTarget } from '../../api/names';
import { took } from '../../i18n/format';
import { reason } from './explain';

export function WhatHappened({
  routing,
  ignoredNames = {},
}: {
  routing: Routing;
  ignoredNames?: Record<string, string>;
}) {
  const { t, i18n } = useLingui();
  const lines: { ok: boolean; text: string }[] = [];
  for (const attempt of routing.attempts) {
    const { entry, model } = splitTarget(attempt.target);
    const service = serviceName(entry);
    if (attempt.outcome === 'ok') {
      const time =
        routing.latencyMs !== null && routing.provider === entry ? took(routing.latencyMs) : null;
      lines.push({
        ok: true,
        text: time
          ? t`${service} answered with ${model}, in ${time}.`
          : t`${service} answered with ${model}.`,
      });
    } else {
      const why = i18n._(reason(attempt.outcome));
      const times = attempt.count > 1 ? t` (${attempt.count} tries)` : '';
      lines.push({
        ok: false,
        text: t`${service} could not answer with ${model}: ${why}.${times}`,
      });
    }
  }
  if (routing.more > 0) {
    lines.push({ ok: false, text: t`And ${routing.more} more tries.` });
  }
  for (const field of routing.ignored) {
    const name = ignoredNames[field] ?? field;
    lines.push({ ok: false, text: t`The service could not use "${name}", so it went without it.` });
  }
  if (lines.length === 0) return null;
  return (
    <div className="flex flex-col gap-2">
      <h3 className="m-0 font-sans text-base font-semibold tracking-normal">
        <Trans>What happened</Trans>
      </h3>
      <ul className="m-0 flex list-none flex-col gap-1.5 p-0">
        {lines.map((line, index) => (
          <li key={index} className="flex items-start gap-2.5">
            {line.ok ? (
              <CircleCheck aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-ok" />
            ) : (
              <CircleMinus aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-warn" />
            )}
            <span>{line.text}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Code to copy into an app, with a copy button. */
import { useLingui } from '@lingui/react/macro';
import { CopyButton } from './CopyButton';

export function CodeBlock({ code, label }: { code: string; label: string }) {
  const { t } = useLingui();
  return (
    <figure className="m-0 flex flex-col gap-2">
      <figcaption className="flex items-center justify-between gap-3 text-sm font-semibold text-text-2">
        {label}
        <CopyButton text={code} variant="quiet" copiedLabel={t`Code copied`} />
      </figcaption>
      <pre
        tabIndex={0}
        className="m-0 overflow-x-auto rounded-2xl bg-(--sm-hero-to) p-4 text-sm leading-relaxed text-(--sm-on-primary)"
      >
        <code>{code}</code>
      </pre>
    </figure>
  );
}

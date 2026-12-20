/**
 * Connect an app: the address to give it, where its key comes from, and a
 * snippet in Python, JavaScript or curl with the routes this gateway has.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery } from '@tanstack/react-query';
import { Link } from '@tanstack/react-router';
import { ArrowRight } from 'lucide-react';
import { useState } from 'react';
import { routesQuery, useSignedIn } from '../../api/admin';
import { CodeBlock } from '../../ui/CodeBlock';
import { CopyButton } from '../../ui/CopyButton';
import { Disclosure } from '../../ui/Disclosure';
import { Panel } from '../../ui/Panel';
import { SegmentedControl } from '../../ui/SegmentedControl';
import { KEY_VARIABLE, type Language, snippet } from './connect';

/** The routes a snippet names when the gateway has none of a kind. */
const SPEAK_ROUTE = 'your-speech-route';
const LISTEN_ROUTE = 'your-transcription-route';

export function ConnectApp({ keyed }: { keyed: boolean }) {
  const { t } = useLingui();
  const signedIn = useSignedIn();
  const routes = useQuery({ ...routesQuery, enabled: signedIn });
  const [language, setLanguage] = useState<Language>('python');
  const base = `${window.location.origin}/v1`;
  const first = (kind: string) => routes.data?.find((route) => route.kind === kind)?.name;
  const target = {
    base,
    speak: first('tts') ?? SPEAK_ROUTE,
    listen: first('stt') ?? LISTEN_ROUTE,
  };
  const link =
    'inline-flex min-h-11 items-center gap-2 self-start font-semibold text-link no-underline hover:text-link-strong';
  return (
    <Panel aria-labelledby="connect-app">
      <h2 id="connect-app" className="m-0 text-xl">
        <Trans>Connect an app</Trans>
      </h2>
      <p className="text-text-2">
        {keyed ? (
          <Trans>
            Any app that works with OpenAI's speech API works here. Give it this address, and a key
            made for it under Access keys as its API key.
          </Trans>
        ) : (
          <Trans>
            Any app that works with OpenAI's speech API works here. Give it this address. Keys are
            not required yet, so any API key the app asks for will do.
          </Trans>
        )}
      </p>
      <div className="flex flex-wrap items-center gap-3">
        <code className="rounded-xl bg-subtle px-3.5 py-2.5 text-base shadow-well">{base}</code>
        <CopyButton text={base} label={t`Copy address`} copiedLabel={t`Address copied`} />
      </div>
      <Link to="/access-keys" className={link}>
        {keyed ? <Trans>Make a key for an app</Trans> : <Trans>Open Access keys</Trans>}
        <ArrowRight aria-hidden="true" className="size-4" />
      </Link>
      <Disclosure title={<Trans>Show a code example</Trans>}>
        <div className="flex flex-col gap-3">
          <SegmentedControl<Language>
            label={t`Language of the example`}
            value={language}
            onChange={setLanguage}
            segments={[
              { id: 'python', label: 'Python' },
              { id: 'javascript', label: 'JavaScript' },
              { id: 'curl', label: 'curl' },
            ]}
          />
          <p className="text-sm text-text-2">
            <Trans>
              It reads the key from the environment variable <code>{KEY_VARIABLE}</code>, so the key
              is never written in the code.
            </Trans>
          </p>
          <CodeBlock
            label={
              language === 'curl'
                ? t`With curl`
                : t`With the OpenAI library for ${languageName(language)}`
            }
            code={snippet(language, target)}
          />
        </div>
      </Disclosure>
    </Panel>
  );
}

function languageName(language: Language): string {
  return language === 'python' ? 'Python' : 'JavaScript';
}

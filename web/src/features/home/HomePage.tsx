/**
 * Home: whether the gateway runs, the way to try it, and how to connect an
 * app. The setup checklist and today's numbers join when the gateway can
 * report them (stages 4b and 4c).
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { Link } from '@tanstack/react-router';
import { ArrowRight, House, Mic, Volume2 } from 'lucide-react';
import { useHealth } from '../../api/queries';
import { useTitle } from '../../app/useTitle';
import { CodeBlock } from '../../ui/CodeBlock';
import { CopyButton } from '../../ui/CopyButton';
import { Disclosure } from '../../ui/Disclosure';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { cn } from '../../ui/cn';

export function HomePage() {
  const { t } = useLingui();
  useTitle(t`Home`);
  const health = useHealth();
  const base = `${window.location.origin}/v1`;
  const title =
    health.data === false ? (
      <Trans>Your speech gateway is not answering</Trans>
    ) : (
      <Trans>Your speech gateway is running</Trans>
    );
  return (
    <>
      <PageHeader area="home" icon={<House className="size-7" />} title={title}>
        {health.data === false ? (
          <Trans>Start it again with speakmux serve, then reload this page.</Trans>
        ) : (
          <Trans>
            Apps can send it text to speak and recordings to write down. Try it here first.
          </Trans>
        )}
      </PageHeader>

      <div className="grid gap-6 tablet:grid-cols-2">
        <TryCard
          area="speak"
          to="/speak"
          icon={<Volume2 className="size-6" />}
          title={<Trans>Turn text into speech</Trans>}
          action={<Trans>Open Speak</Trans>}
        >
          <Trans>Type a sentence, pick a voice and hear it in a few seconds.</Trans>
        </TryCard>
        <TryCard
          area="listen"
          to="/listen"
          icon={<Mic className="size-6" />}
          title={<Trans>Turn speech into text</Trans>}
          action={<Trans>Open Listen</Trans>}
        >
          <Trans>Record yourself or drop in a recording, and get the words back.</Trans>
        </TryCard>
      </div>

      <Panel aria-labelledby="connect-app">
        <h2 id="connect-app" className="m-0 text-xl">
          <Trans>Connect an app</Trans>
        </h2>
        <p className="text-text-2">
          <Trans>
            Any app that works with OpenAI's speech API works here. Give it this address, and one of
            the gateway keys of your settings file as its API key.
          </Trans>
        </p>
        <div className="flex flex-wrap items-center gap-3">
          <code className="rounded-xl bg-subtle px-3.5 py-2.5 text-base shadow-well">{base}</code>
          <CopyButton text={base} label={t`Copy address`} copiedLabel={t`Address copied`} />
        </div>
        <Disclosure title={<Trans>Show a code example</Trans>}>
          <CodeBlock
            label={t`Python, with the OpenAI library`}
            code={[
              'import os',
              'from openai import OpenAI',
              '',
              `client = OpenAI(base_url="${base}",`,
              '                api_key=os.environ["SPEAKMUX_GATEWAY_KEY"])',
              'speech = client.audio.speech.create(',
              '    model="default-tts", voice="troy", input="Hello!")',
              'speech.write_to_file("hello.wav")',
            ].join('\n')}
          />
        </Disclosure>
      </Panel>
    </>
  );
}

function TryCard({
  area,
  to,
  icon,
  title,
  action,
  children,
}: {
  area: 'speak' | 'listen';
  to: '/speak' | '/listen';
  icon: React.ReactNode;
  title: React.ReactNode;
  action: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <Panel
      className={cn(
        `area-${area}`,
        'transition-[transform,box-shadow] duration-300 ease-sm hover:-translate-y-1 hover:shadow-raised',
      )}
    >
      <span
        aria-hidden="true"
        className="grid size-12 place-items-center rounded-2xl bg-(--area-soft) text-(--area-ink)"
      >
        {icon}
      </span>
      <h2 className="m-0 text-xl">{title}</h2>
      <p className="text-text-2">{children}</p>
      <Link
        to={to}
        className="inline-flex min-h-11 items-center gap-2 self-start font-semibold text-link no-underline hover:text-link-strong"
      >
        {action}
        <ArrowRight aria-hidden="true" className="size-4" />
      </Link>
    </Panel>
  );
}

/**
 * Talk: hold a spoken conversation with a voice agent of the settings file,
 * and read both sides of it.
 */
import { useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { MessagesSquare } from 'lucide-react';
import { useModels } from '../../api/queries';
import type { Conversation } from '../../api/talk';
import { useTitle } from '../../app/useTitle';
import { canRecord } from '../../audio/microphone';
import { CodeBlock } from '../../ui/CodeBlock';
import { EmptyState } from '../../ui/EmptyState';
import { Notice } from '../../ui/Notice';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { Select } from '../../ui/Select';
import { Skeleton } from '../../ui/Skeleton';
import { MicButton } from '../shared/MicButton';
import { MicProblem } from '../shared/MicProblem';
import { RequestError } from '../shared/RequestError';
import { TalkWords } from './TalkWords';
import { useTalk } from './useTalk';

/** An agent as the settings file has it, for someone who has none yet. */
const EXAMPLE = `[agents.assistant]
listen = "your-listening-route"
speak = "your-speaking-route"
voice = "a-voice-of-that-route"

[agents.assistant.llm]
base_url = "http://localhost:11434/v1"
model = "llama3.2"`;

export function TalkPage() {
  const { t } = useLingui();
  useTitle(t`Talk`);
  const agents = useModels('agent');
  const [chosen, setChosen] = useState<string | null>(null);
  const { talk, microphone, problem, start, stop } = useTalk();
  const names = agents.data?.map((agent) => agent.id) ?? [];
  const agent = names.find((name) => name === chosen) ?? names[0] ?? null;

  return (
    <>
      <PageHeader
        area="talk"
        icon={<MessagesSquare aria-hidden="true" className="size-7" />}
        title={<Trans>Talk</Trans>}
      >
        <Trans>
          Speak with a voice agent. It hears you, thinks with the language model you chose and
          answers aloud.
        </Trans>
      </PageHeader>
      {agents.isPending ? (
        <div aria-busy="true" aria-label={t`Loading voice agents`}>
          <Skeleton className="h-60 w-full" />
        </div>
      ) : agents.isError ? (
        <RequestError error={agents.error} />
      ) : agent === null ? (
        <NoAgent />
      ) : (
        <Panel aria-label={t`Conversation`} className="area-talk">
          <Select
            className="tablet:max-w-md"
            label={t`Voice agent`}
            options={names.map((name) => ({ id: name, label: name }))}
            value={agent}
            isDisabled={microphone !== 'off'}
            onChange={setChosen}
          />
          <div className="flex flex-col items-center gap-4 py-4 text-center">
            <MicButton
              isOn={microphone === 'on'}
              label={microphone === 'on' ? t`End the conversation` : t`Start talking`}
              isDisabled={!canRecord()}
              isPending={microphone === 'asking'}
              onPress={() => (microphone === 'on' ? stop() : void start(agent))}
            />
            {microphone === 'on' ? (
              <p role="status" className="m-0 font-semibold">
                <Now talk={talk} />
              </p>
            ) : (
              <Before />
            )}
            {problem !== null ? <MicProblem problem={problem} /> : null}
          </div>
          {talk !== null ? <TalkWords talk={talk} /> : null}
        </Panel>
      )}
    </>
  );
}

/** What happens now, in a few words. */
function Now({ talk }: { talk: Conversation | null }) {
  if (talk === null || talk.status === 'opening') return <Trans>Connecting…</Trans>;
  switch (talk.now) {
    case 'hearing':
      return <Trans>It hears you</Trans>;
    case 'thinking':
      return <Trans>It is thinking</Trans>;
    case 'speaking':
      return <Trans>It is speaking. Talk over it to stop it.</Trans>;
    default:
      return <Trans>Your turn: say something</Trans>;
  }
}

/** What to know before the first word. */
function Before() {
  return (
    <p className="m-0 flex max-w-md flex-col gap-1">
      <span className="font-semibold">
        <Trans>Press and speak</Trans>
      </span>
      <span className="text-sm text-text-2">
        {canRecord() ? (
          <Trans>
            What the microphone hears goes to the services of the agent until you end the
            conversation. With headphones the agent does not hear itself.
          </Trans>
        ) : (
          <Trans>The microphone needs the page to be opened on this computer, or over HTTPS.</Trans>
        )}
      </span>
    </p>
  );
}

function NoAgent() {
  const { t } = useLingui();
  return (
    <>
      <EmptyState
        icon={<MessagesSquare className="size-8" />}
        title={<Trans>No voice agent is set up yet</Trans>}
      >
        <Trans>
          An agent is one route to listen, one to speak and a language model between them. Add one
          to the settings file, as below, then load this page again.
        </Trans>
      </EmptyState>
      <CodeBlock code={EXAMPLE} label={t`Example of a voice agent`} />
      <Notice>
        <Trans>
          The language model can be on this computer or a service with an address like OpenAI's. Its
          key goes in an environment variable, named with key = "env:NAME".
        </Trans>
      </Notice>
    </>
  );
}

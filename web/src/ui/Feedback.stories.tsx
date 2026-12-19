import type { Meta, StoryObj } from '@storybook/react-vite';
import { Inbox } from 'lucide-react';
import { Badge } from './Badge';
import { Button } from './Button';
import { EmptyState } from './EmptyState';
import { Notice } from './Notice';
import { Panel } from './Panel';
import { ServiceBadge } from './ServiceBadge';
import { Skeleton } from './Skeleton';
import { Dots, Spinner } from './Spinner';
import { useToast } from './Toast';
import { Waveform } from './Waveform';

const meta = {
  title: 'Building blocks/Feedback',
} satisfies Meta;

export default meta;
type Story = StoryObj<typeof meta>;

export const Notices: Story = {
  render: () => (
    <div className="grid max-w-2xl gap-4">
      <Notice tone="info" title="The gateway needs a key">
        Paste one of the gateway keys from the settings file.
      </Notice>
      <Notice tone="ok" title="Done in 1.2 seconds" />
      <Notice tone="warn" title="Groq was busy, so Gemini answered" />
      <Notice tone="bad" title="Every service refused" action={<Button>Try again</Button>}>
        Each one said it had run out of its quota.
      </Notice>
    </div>
  ),
};

export const Badges: Story = {
  render: () => (
    <div className="flex flex-wrap items-center gap-3">
      <Badge tone="ok">Running</Badge>
      <Badge tone="warn">Slow</Badge>
      <Badge tone="bad">Down</Badge>
      <Badge tone="info">Route</Badge>
      <Badge>Not tried</Badge>
      <ServiceBadge entry="groq/whisper-large-v3" />
      <ServiceBadge entry="gemini/gemini-tts" />
      <ServiceBadge entry="deepgram/nova-3" size="small" />
    </div>
  ),
};

export const Waiting: Story = {
  render: () => (
    <div className="grid max-w-xl gap-6">
      <div className="flex items-center gap-4">
        <Spinner className="size-6" />
        <Dots />
        <Waveform playing className="h-10 w-40" />
      </div>
      <Panel className="grid gap-3 p-6">
        <Skeleton className="h-6 w-1/2" />
        <Skeleton className="h-4 w-full" />
        <Skeleton className="h-4 w-4/5" />
      </Panel>
    </div>
  ),
};

export const Empty: Story = {
  render: () => (
    <Panel className="max-w-xl p-6">
      <EmptyState
        icon={<Inbox aria-hidden="true" className="size-6" />}
        title="No requests yet"
        action={<Button>Open Speak</Button>}
      >
        Requests show here as apps send them.
      </EmptyState>
    </Panel>
  ),
};

function ToastDemo() {
  const toast = useToast();
  return (
    <div className="flex gap-3">
      <Button onPress={() => toast.show('Text copied', 'ok')}>Show a confirmation</Button>
      <Button
        variant="secondary"
        onPress={() => toast.show('The browser did not allow copying.', 'bad')}
      >
        Show a problem
      </Button>
    </div>
  );
}

export const Toasts: Story = { render: () => <ToastDemo /> };

import { useState } from 'react';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { Info } from 'lucide-react';
import { Button } from './Button';
import { CodeBlock } from './CodeBlock';
import { Dialog } from './Dialog';
import { Disclosure } from './Disclosure';
import { IconButton } from './IconButton';
import { Tooltip } from './Tooltip';

const meta = {
  title: 'Building blocks/Overlays',
} satisfies Meta;

export default meta;
type Story = StoryObj<typeof meta>;

function DialogDemo() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button onPress={() => setOpen(true)}>Open the dialog</Button>
      <Dialog title="Remove this route?" isOpen={open} onOpenChange={setOpen} isDismissable>
        {(close) => (
          <div className="grid gap-4">
            <p>Apps that ask for it will get an error until you add it again.</p>
            <div className="flex justify-end gap-3">
              <Button variant="secondary" onPress={close}>
                Keep it
              </Button>
              <Button variant="danger" onPress={close}>
                Remove
              </Button>
            </div>
          </div>
        )}
      </Dialog>
    </>
  );
}

export const Dialogs: Story = { render: () => <DialogDemo /> };

export const Tooltips: Story = {
  render: () => (
    <div className="flex items-center gap-6 p-10">
      <IconButton label="About recording">
        <Info aria-hidden="true" className="size-5" />
      </IconButton>
      <Tooltip text="Takes a few seconds the first time">
        <Button variant="secondary">Hover or focus me</Button>
      </Tooltip>
    </div>
  ),
};

export const Disclosures: Story = {
  render: () => (
    <div className="max-w-2xl">
      <Disclosure title="Show a code example">
        <CodeBlock
          label="curl"
          code={`curl http://127.0.0.1:8080/v1/audio/speech \\\n  -d '{"model":"everyday-voice","input":"Hello","voice":"alloy"}' \\\n  -o hello.mp3`}
        />
      </Disclosure>
    </div>
  ),
};

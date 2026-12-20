import type { Meta, StoryObj } from '@storybook/react-vite';
import { Copy, Mic, Play, Trash2 } from 'lucide-react';
import { Button } from './Button';
import { IconButton } from './IconButton';
import { CopyButton } from './CopyButton';

const meta = {
  title: 'Building blocks/Buttons',
  component: Button,
  args: { children: 'Make it speak', variant: 'primary', size: 'normal', isDisabled: false },
  argTypes: {
    variant: { control: 'inline-radio', options: ['primary', 'secondary', 'quiet', 'danger'] },
    size: { control: 'inline-radio', options: ['normal', 'big'] },
  },
} satisfies Meta<typeof Button>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Playground: Story = {};

export const AllKinds: Story = {
  render: () => (
    <div className="flex flex-wrap items-center gap-3">
      <Button variant="primary" size="big">
        <Play aria-hidden="true" className="size-5" /> Make it speak
      </Button>
      <Button variant="primary">Save</Button>
      <Button variant="secondary">
        <Copy aria-hidden="true" className="size-4" /> Copy address
      </Button>
      <Button variant="quiet">Show a code example</Button>
      <Button variant="danger">
        <Trash2 aria-hidden="true" className="size-4" /> Remove
      </Button>
      <Button isDisabled>Not ready</Button>
    </div>
  ),
};

export const Icons: Story = {
  render: () => (
    <div className="flex items-center gap-3">
      <IconButton label="Record">
        <Mic aria-hidden="true" className="size-5" />
      </IconButton>
      <IconButton label="Record" tone="primary">
        <Mic aria-hidden="true" className="size-5" />
      </IconButton>
      <CopyButton text="http://127.0.0.1:8080/v1" />
    </div>
  ),
};

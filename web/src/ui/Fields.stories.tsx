import { useState } from 'react';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { Sun, Moon, Monitor } from 'lucide-react';
import { TextField } from './Field';
import { Select, type SelectOption } from './Select';
import { Switch } from './Switch';
import { SegmentedControl } from './SegmentedControl';

const meta = {
  title: 'Building blocks/Fields',
} satisfies Meta;

export default meta;
type Story = StoryObj<typeof meta>;

export const Text: Story = {
  render: () => (
    <div className="grid max-w-xl gap-6">
      <TextField
        label="Text to speak"
        multiline
        rows={4}
        defaultValue="It may rain this evening."
      />
      <TextField label="Words to expect" hint="Names and terms the recording may contain." />
      <TextField
        label="Speed"
        defaultValue="9"
        errorMessage="Choose a speed from 0.25 to 4."
        isInvalid
      />
      <TextField label="ગુજરાતી" inputLang="gu" defaultValue="આજે સાંજે વરસાદ પડી શકે છે." />
    </div>
  ),
};

const options: SelectOption[] = [
  { id: 'everyday-voice', label: 'everyday-voice', detail: 'Route', group: 'Routes' },
  { id: 'groq/playai-tts', label: 'playai-tts', detail: 'Groq', group: 'Services' },
  { id: 'gemini/gemini-tts', label: 'gemini-tts', detail: 'Gemini', group: 'Services' },
];

function SelectDemo() {
  const [value, setValue] = useState<string | null>('everyday-voice');
  return (
    <div className="max-w-md">
      <Select
        label="Route or service"
        options={options}
        value={value}
        onChange={setValue}
        hint="A route tries its services in order."
      />
    </div>
  );
}

export const Choice: Story = { render: () => <SelectDemo /> };

function ToggleDemo() {
  const [look, setLook] = useState<'light' | 'dark' | 'auto'>('auto');
  return (
    <div className="grid max-w-md gap-6">
      <Switch defaultSelected>Compare services side by side</Switch>
      <SegmentedControl
        label="Look"
        showLabel
        value={look}
        onChange={setLook}
        segments={[
          { id: 'light', label: 'Light', icon: <Sun aria-hidden="true" className="size-4" /> },
          { id: 'dark', label: 'Dark', icon: <Moon aria-hidden="true" className="size-4" /> },
          { id: 'auto', label: 'Auto', icon: <Monitor aria-hidden="true" className="size-4" /> },
        ]}
      />
    </div>
  );
}

export const Toggles: Story = { render: () => <ToggleDemo /> };

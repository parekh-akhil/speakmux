/**
 * A choice from a list, opened as a popover with full keyboard support.
 */
import type { Key, ReactNode } from 'react';
import { Check, ChevronDown } from 'lucide-react';
import {
  Button,
  Label,
  ListBox,
  ListBoxItem,
  ListBoxSection,
  Header,
  Popover,
  Select as AriaSelect,
  SelectValue,
  Text,
} from 'react-aria-components';
import { boxClass } from './Field';
import { cn } from './cn';

export interface SelectOption {
  id: string;
  label: string;
  /** A second line under the label. */
  detail?: string;
  /** The heading of the group the option is in, if any. */
  group?: string;
}

export interface SelectProps {
  label: ReactNode;
  options: SelectOption[];
  value: string | null;
  onChange: (value: string) => void;
  hint?: ReactNode;
  placeholder?: string;
  isDisabled?: boolean;
  className?: string;
}

/** A labelled list to pick one option from. */
export function Select({
  label,
  options,
  value,
  onChange,
  hint,
  placeholder,
  isDisabled,
  className,
}: SelectProps) {
  const groups = new Map<string, SelectOption[]>();
  for (const option of options) {
    const group = option.group ?? '';
    groups.set(group, [...(groups.get(group) ?? []), option]);
  }
  const item = (option: SelectOption) => (
    <ListBoxItem
      key={option.id}
      id={option.id}
      textValue={option.label}
      className="group flex min-h-11 cursor-pointer items-center gap-3 rounded-xl px-3 py-2 outline-none data-[focused]:bg-hover data-[selected]:font-semibold"
    >
      <span className="flex min-w-0 flex-1 flex-col">
        <Text slot="label">{option.label}</Text>
        {option.detail ? (
          <Text slot="description" className="text-sm text-text-2">
            {option.detail}
          </Text>
        ) : null}
      </span>
      <Check aria-hidden="true" className="invisible size-4 group-data-[selected]:visible" />
    </ListBoxItem>
  );
  return (
    <AriaSelect
      selectedKey={value}
      onSelectionChange={(key: Key | null) => {
        if (key !== null) onChange(String(key));
      }}
      isDisabled={isDisabled}
      placeholder={placeholder}
      className={cn('flex flex-col gap-1.5', className)}
    >
      <Label className="font-semibold">{label}</Label>
      <Button
        className={cn(
          boxClass,
          'flex min-h-11.5 cursor-pointer items-center justify-between gap-2 text-left data-[disabled]:opacity-60',
        )}
      >
        <SelectValue className="truncate data-[placeholder]:text-muted">
          {({ selectedText, isPlaceholder, defaultChildren }) =>
            isPlaceholder ? defaultChildren : selectedText
          }
        </SelectValue>
        <ChevronDown aria-hidden="true" className="size-4 shrink-0" />
      </Button>
      {hint ? (
        <Text slot="description" className="text-sm text-text-2">
          {hint}
        </Text>
      ) : null}
      <Popover className="sm-pop max-h-80 min-w-(--trigger-width) overflow-auto rounded-2xl bg-panel p-1.5 shadow-overlay">
        <ListBox className="outline-none">
          {[...groups.entries()].map(([group, items]) =>
            group === '' ? (
              items.map(item)
            ) : (
              <ListBoxSection key={group} id={group}>
                <Header className="px-3 pt-2 pb-1 text-sm font-semibold text-text-2">
                  {group}
                </Header>
                {items.map(item)}
              </ListBoxSection>
            ),
          )}
        </ListBox>
      </Popover>
    </AriaSelect>
  );
}

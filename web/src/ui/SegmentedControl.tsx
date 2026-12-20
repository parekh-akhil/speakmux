/**
 * A few choices side by side, one selected, such as Light, Dark and Auto.
 * Arrow keys move between them, as in a radio group.
 */
import type { ReactNode } from 'react';
import { Label, Radio, RadioGroup } from 'react-aria-components';
import { cn } from './cn';

export interface Segment<T extends string> {
  id: T;
  label: string;
  icon?: ReactNode;
}

export function SegmentedControl<T extends string>({
  label,
  segments,
  value,
  onChange,
  showLabel = false,
  className,
}: {
  label: string;
  segments: Segment<T>[];
  value: T;
  onChange: (value: T) => void;
  showLabel?: boolean;
  className?: string;
}) {
  return (
    <RadioGroup
      value={value}
      onChange={(next) => onChange(next as T)}
      orientation="horizontal"
      aria-label={showLabel ? undefined : label}
      className={cn('flex flex-col gap-1.5', className)}
    >
      {showLabel ? <Label className="font-semibold">{label}</Label> : null}
      <div className="flex flex-wrap gap-1 rounded-2xl bg-subtle p-1 shadow-well">
        {segments.map((segment) => (
          <Radio
            key={segment.id}
            value={segment.id}
            className="flex min-h-11 flex-1 cursor-pointer items-center justify-center gap-1.5 rounded-xl px-3 text-sm font-semibold text-text-2 transition-[background,color] duration-200 data-[hovered]:text-text data-[selected]:bg-panel data-[selected]:text-text data-[selected]:shadow-panel data-[focus-visible]:outline-3 data-[focus-visible]:outline-focus"
          >
            {segment.icon}
            {segment.label}
          </Radio>
        ))}
      </div>
    </RadioGroup>
  );
}

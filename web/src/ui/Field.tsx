/**
 * Text fields: a label, the box, an optional hint and an error, tied
 * together for screen readers by React Aria.
 */
import type { ReactNode } from 'react';
import {
  FieldError,
  Input,
  Label,
  Text,
  TextArea,
  TextField as AriaTextField,
  type TextFieldProps as AriaTextFieldProps,
} from 'react-aria-components';
import { cn } from './cn';

/** The look of a box people type in. */
export const boxClass =
  'w-full rounded-field border border-field-border bg-subtle px-3.5 py-2.5 text-base text-text shadow-well transition-[border-color,background,box-shadow] duration-200 placeholder:text-muted data-[focused]:border-field-focus data-[focused]:bg-panel data-[invalid]:border-bad';

export interface TextFieldProps extends Omit<AriaTextFieldProps, 'className' | 'children'> {
  label: ReactNode;
  hint?: ReactNode;
  /** Shown next to the label, such as "(optional)". */
  labelNote?: ReactNode;
  placeholder?: string;
  multiline?: boolean;
  rows?: number;
  inputLang?: string;
  className?: string;
  boxClassName?: string;
  errorMessage?: string;
  /** A control inside the end of a one-line box, such as Show password. */
  trailing?: ReactNode;
}

/** A labelled text box, one line or several. */
export function TextField({
  label,
  hint,
  labelNote,
  placeholder,
  multiline = false,
  rows = 4,
  inputLang,
  className,
  boxClassName,
  errorMessage,
  trailing,
  ...props
}: TextFieldProps) {
  return (
    <AriaTextField {...props} className={cn('flex flex-col gap-1.5', className)}>
      <Label className="font-semibold">
        {label}
        {labelNote ? <span className="font-normal text-muted"> {labelNote}</span> : null}
      </Label>
      {multiline ? (
        <TextArea
          rows={rows}
          lang={inputLang}
          placeholder={placeholder}
          className={cn(boxClass, 'min-h-32 resize-y text-lg', boxClassName)}
        />
      ) : (
        <div className="relative">
          <Input
            lang={inputLang}
            placeholder={placeholder}
            className={cn(boxClass, 'min-h-11.5', trailing ? 'pe-14' : null, boxClassName)}
          />
          {trailing ? (
            <div className="absolute inset-y-0 end-1 flex items-center">{trailing}</div>
          ) : null}
        </div>
      )}
      {hint ? (
        <Text slot="description" className="text-sm text-text-2">
          {hint}
        </Text>
      ) : null}
      <FieldError className="text-sm font-semibold text-bad">{errorMessage}</FieldError>
    </AriaTextField>
  );
}

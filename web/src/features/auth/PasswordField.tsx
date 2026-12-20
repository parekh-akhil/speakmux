/**
 * A password box with Show password. Paste and password managers are
 * welcome: nothing blocks them, and `autoComplete` tells a manager whether
 * to fill the saved password or offer a new one.
 */
import { useState } from 'react';
import { useLingui } from '@lingui/react/macro';
import { Eye, EyeOff } from 'lucide-react';
import { TextField } from '../../ui/Field';
import { IconButton } from '../../ui/IconButton';

export function PasswordField({
  label,
  value,
  onChange,
  isNew,
  hint,
  errorMessage,
  autoFocus,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** Whether the password is a new one, which a manager may offer to make. */
  isNew: boolean;
  hint?: React.ReactNode;
  errorMessage?: string;
  autoFocus?: boolean;
}) {
  const { t } = useLingui();
  const [shown, setShown] = useState(false);
  return (
    <TextField
      label={label}
      value={value}
      onChange={onChange}
      type={shown ? 'text' : 'password'}
      name="password"
      autoComplete={isNew ? 'new-password' : 'current-password'}
      autoFocus={autoFocus}
      hint={hint}
      isInvalid={errorMessage !== undefined}
      errorMessage={errorMessage}
      isRequired
      trailing={
        <IconButton
          label={shown ? t`Hide password` : t`Show password`}
          onPress={() => setShown((now) => !now)}
          className="size-10 border-transparent bg-transparent"
        >
          {shown ? (
            <EyeOff aria-hidden="true" className="size-5" />
          ) : (
            <Eye aria-hidden="true" className="size-5" />
          )}
        </IconButton>
      }
    />
  );
}

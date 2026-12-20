/**
 * Copies text to the clipboard and says so, on the button and in a toast.
 */
import { useState } from 'react';
import { Check, Copy } from 'lucide-react';
import { useLingui } from '@lingui/react/macro';
import { Button, type ButtonVariant } from './Button';
import { useToast } from './Toast';

export function CopyButton({
  text,
  label,
  copiedLabel,
  variant = 'secondary',
}: {
  text: string;
  label?: string;
  copiedLabel?: string;
  variant?: ButtonVariant;
}) {
  const { t } = useLingui();
  const toast = useToast();
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      toast.show(copiedLabel ?? t`Copied`);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      toast.show(t`The browser did not allow copying. Select the text and copy it instead.`, 'bad');
    }
  };
  return (
    <Button variant={variant} onPress={() => void copy()}>
      {copied ? (
        <Check aria-hidden="true" className="size-4" />
      ) : (
        <Copy aria-hidden="true" className="size-4" />
      )}
      {copied ? (copiedLabel ?? t`Copied`) : (label ?? t`Copy`)}
    </Button>
  );
}

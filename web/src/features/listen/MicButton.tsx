/** The big round button of the microphone, with a pulsing ring while it is on. */
import { Mic, Square } from 'lucide-react';
import { Button } from '../../ui/Button';

export function MicButton({
  isOn,
  label,
  onPress,
  isDisabled = false,
  isPending = false,
}: {
  isOn: boolean;
  label: string;
  onPress: () => void;
  isDisabled?: boolean;
  isPending?: boolean;
}) {
  const button = (
    <Button
      variant="primary"
      aria-label={label}
      isDisabled={isDisabled}
      isPending={isPending}
      className="size-28 rounded-full bg-none! bg-(--area)! border-(--area)!"
      onPress={onPress}
    >
      {isOn ? (
        <Square aria-hidden="true" className="size-9 fill-current" />
      ) : (
        <Mic aria-hidden="true" className="size-10" />
      )}
    </Button>
  );
  if (!isOn) return button;
  return (
    <span className="relative grid size-28 place-items-center text-(--area)">
      {/* The ring is drawn over the button, so it must let presses through. */}
      <span
        aria-hidden="true"
        className="sm-ring pointer-events-none absolute inset-0 rounded-full border-[3px] border-current"
      />
      {button}
    </span>
  );
}

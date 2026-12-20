/**
 * Bars that stand for a clip. It is decoration only: the player next to it
 * has the name and the state. The bars move while the clip plays.
 */
import { cn } from './cn';

/** Heights of the bars, from 0 to 1, the same for every clip. */
const BARS = [
  0.35, 0.6, 0.45, 0.8, 0.55, 0.95, 0.4, 0.7, 0.5, 0.85, 0.3, 0.65, 0.9, 0.45, 0.75, 0.35, 0.6, 0.5,
  0.8, 0.4, 0.7, 0.55, 0.95, 0.45, 0.65, 0.3, 0.6, 0.85, 0.5, 0.4,
];

export function Waveform({ playing, className }: { playing: boolean; className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn('flex h-10 min-w-0 flex-1 items-center gap-[3px]', className)}
    >
      {BARS.map((height, index) => (
        <span
          key={index}
          className={cn(
            'w-1 flex-1 rounded-full bg-(--area) opacity-60',
            playing && 'sm-wave opacity-90',
          )}
          style={{
            height: `${Math.round(height * 100)}%`,
            animationDelay: playing ? `${(index % 6) * 0.09}s` : undefined,
          }}
        />
      ))}
    </span>
  );
}

/**
 * A rating of one Speak result, from 1 to 5, kept in this browser only
 * (see `ratings.ts`). The voice picker shows each voice's average.
 */
import { useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { Star } from 'lucide-react';
import { Label, Radio, RadioGroup } from 'react-aria-components';
import { cn } from '../../ui/cn';
import { rate, today } from './ratings';

const STARS = [1, 2, 3, 4, 5] as const;

export function RateResult({
  asked,
  voice,
  answered,
}: {
  asked: string;
  voice: string;
  answered: string;
}) {
  const { t } = useLingui();
  const [stars, setStars] = useState<number | null>(null);
  const shown = stars ?? 0;
  return (
    <RadioGroup
      value={stars === null ? null : String(stars)}
      onChange={(value) => {
        const chosen = Number(value);
        if (stars === null) {
          rate({ asked, voice, answered, day: today(), stars: chosen });
        }
        setStars(chosen);
      }}
      isDisabled={stars !== null}
      orientation="horizontal"
      className="flex flex-wrap items-center gap-x-3 gap-y-1"
    >
      <Label className="text-sm font-semibold text-text-2">
        <Trans>How good was this voice?</Trans>
      </Label>
      <div className="flex gap-0.5">
        {STARS.map((star) => (
          <Radio
            key={star}
            value={String(star)}
            aria-label={star === 1 ? t`1 star` : t`${star} stars`}
            className="grid size-11 cursor-pointer place-items-center rounded-xl text-text-2 data-[disabled]:cursor-default data-[hovered]:text-text data-[focus-visible]:outline-3 data-[focus-visible]:outline-focus"
          >
            <Star
              aria-hidden="true"
              className={cn('size-6', star <= shown ? 'fill-current text-(--sm-speak-ink)' : '')}
            />
          </Radio>
        ))}
      </div>
      {stars !== null ? (
        <p className="text-sm text-text-2" aria-live="polite">
          <Trans>Rated {stars} of 5. Kept in this browser only.</Trans>
        </p>
      ) : null}
    </RadioGroup>
  );
}

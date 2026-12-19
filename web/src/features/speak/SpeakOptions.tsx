/** More options of Speak: file type, speed, how to say it, and language. */
import { Trans, useLingui } from '@lingui/react/macro';
import { Disclosure } from '../../ui/Disclosure';
import { TextField } from '../../ui/Field';
import { Panel } from '../../ui/Panel';
import { Select } from '../../ui/Select';

export interface Options {
  format: string;
  speed: number;
  instructions: string;
  language: string;
}

export const DEFAULT_OPTIONS: Options = { format: 'wav', speed: 1, instructions: '', language: '' };

const SPEEDS = [0.75, 1, 1.25, 1.5];

export function SpeakOptions({
  value,
  onChange,
}: {
  value: Options;
  onChange: (value: Options) => void;
}) {
  const { t } = useLingui();
  return (
    <Panel className="py-3 tablet:py-3">
      <Disclosure title={<Trans>More options</Trans>}>
        <div className="grid gap-5 pb-3 tablet:grid-cols-2">
          <Select
            label={t`File type`}
            value={value.format}
            onChange={(format) => onChange({ ...value, format })}
            hint={
              <Trans>WAV works with every service. Others only where the service makes them.</Trans>
            }
            options={[
              { id: 'wav', label: t`WAV (works with every service)` },
              { id: 'mp3', label: 'MP3' },
              { id: 'flac', label: 'FLAC' },
              { id: 'ogg', label: 'OGG' },
              { id: 'opus', label: 'Opus' },
            ]}
          />
          <Select
            label={t`Speed`}
            value={String(value.speed)}
            onChange={(speed) => onChange({ ...value, speed: Number(speed) })}
            hint={
              <Trans>Not every service can change speed. The result says when one could not.</Trans>
            }
            options={SPEEDS.map((speed) => ({
              id: String(speed),
              label: speed === 1 ? t`Normal` : `${speed}×`,
            }))}
          />
          <TextField
            label={t`How to say it`}
            labelNote={t`(optional)`}
            placeholder={t`For example: calm and friendly`}
            value={value.instructions}
            onChange={(instructions) => onChange({ ...value, instructions })}
            hint={
              <Trans>
                Services that can't follow this speak without it, and the result says so.
              </Trans>
            }
          />
          <Select
            label={t`Language`}
            value={value.language || 'none'}
            onChange={(language) =>
              onChange({ ...value, language: language === 'none' ? '' : language })
            }
            hint={<Trans>Most services find the language from the text.</Trans>}
            options={[
              { id: 'none', label: t`Let the service decide` },
              { id: 'en', label: t`English` },
              { id: 'hi', label: t`Hindi` },
              { id: 'gu', label: t`Gujarati` },
            ]}
          />
        </div>
      </Disclosure>
    </Panel>
  );
}

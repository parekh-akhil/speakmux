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

const FORMATS = [
  { id: 'mp3', label: 'MP3' },
  { id: 'flac', label: 'FLAC' },
  { id: 'ogg', label: 'OGG' },
  { id: 'opus', label: 'Opus' },
];

export function SpeakOptions({
  value,
  formats,
  onChange,
}: {
  value: Options;
  /** The formats the chosen models make, or null when any may be asked for. */
  formats: string[] | null;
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
              formats === null ? (
                <Trans>
                  WAV works with every service. Others only where the service makes them.
                </Trans>
              ) : (
                <Trans>Only the file types the chosen services make are listed.</Trans>
              )
            }
            options={[
              { id: 'wav', label: t`WAV (works with every service)` },
              ...FORMATS.filter((format) => formats === null || formats.includes(format.id)),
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

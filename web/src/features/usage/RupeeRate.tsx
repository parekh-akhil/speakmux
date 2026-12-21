/**
 * The rupees to a dollar that a price in rupees, such as Gnani's, is
 * converted at for an estimate: `inr_per_usd` of `[usage]`. It can be changed
 * here, with Undo, when the gateway runs from a settings file. Each request
 * keeps the rate it was converted at, so a change applies to requests from
 * then on.
 */
import { useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { IndianRupee } from 'lucide-react';
import type { Usage } from '../../api/admin';
import { rupees } from '../../i18n/format';
import { Button } from '../../ui/Button';
import { TextField } from '../../ui/Field';
import { Panel } from '../../ui/Panel';
import { SettingsOutcome, useSettings } from '../settings/useSettings';

/** The highest rate the gateway takes. */
const MOST = 10_000;

/** `text` as a rate the gateway takes, or null. */
function rateOf(text: string): number | null {
  const value = Number(text.trim().replace(',', '.'));
  if (text.trim() === '' || !Number.isFinite(value) || value <= 0 || value > MOST) return null;
  return Math.round(value * 100) / 100;
}

export function RupeeRate({ usage }: { usage: Usage }) {
  const { t } = useLingui();
  const settings = useSettings();
  const [text, setText] = useState(String(usage.inr_per_usd));
  const rate = rateOf(text);
  const current = rupees(usage.inr_per_usd);
  const fallback = rupees(usage.default_inr_per_usd);
  const save = async (inr_per_usd: number | null) => {
    const saved = await settings.save([{ op: 'usage_rate', inr_per_usd }]);
    if (saved) setText(String(inr_per_usd ?? usage.default_inr_per_usd));
  };
  return (
    <Panel aria-labelledby="rupee-rate" className="gap-4">
      <h2 id="rupee-rate" className="m-0 flex items-center gap-2 text-xl">
        <IndianRupee aria-hidden="true" className="size-5" />
        <Trans>Prices in rupees</Trans>
      </h2>
      <p className="m-0">
        <Trans>
          A service that prices in rupees, such as Gnani, is converted to dollars at {current} a
          dollar. Each request keeps the rate it was converted at.
        </Trans>
      </p>
      {settings.canChange ? (
        <form
          className="flex flex-wrap items-end gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            if (rate !== null) void save(rate);
          }}
        >
          <TextField
            label={t`Rupees to a dollar`}
            value={text}
            onChange={setText}
            inputMode="decimal"
            isInvalid={rate === null}
            errorMessage={t`Type a number above 0 and at most 10,000.`}
            className="w-56"
          />
          <Button
            type="submit"
            variant="primary"
            isDisabled={settings.busy || rate === null || rate === usage.inr_per_usd}
          >
            <Trans>Save rate</Trans>
          </Button>
          {usage.inr_per_usd !== usage.default_inr_per_usd ? (
            <Button isDisabled={settings.busy} onPress={() => void save(null)}>
              <Trans>Use the default, {fallback}</Trans>
            </Button>
          ) : null}
        </form>
      ) : settings.read ? (
        <p className="m-0 text-sm text-text-2">
          <Trans>To change it, set inr_per_usd in the [usage] section of the settings file.</Trans>
        </p>
      ) : null}
      <SettingsOutcome settings={settings} />
    </Panel>
  );
}

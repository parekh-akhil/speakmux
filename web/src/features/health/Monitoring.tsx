/**
 * Whether the gateway counts for a monitoring tool of the owner's own, who
 * may read the numbers and where they are sent. The switch turns it on and
 * off, with Undo; the rest is changed with a command or in the settings file.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import type { MetricsSettings } from '../../api/admin';
import { timeOfDay } from '../../i18n/format';
import { CodeBlock } from '../../ui/CodeBlock';
import { Notice } from '../../ui/Notice';
import { Panel } from '../../ui/Panel';
import { Switch } from '../../ui/Switch';
import { SettingsOutcome, useSettings } from '../settings/useSettings';

export function Monitoring({ metrics }: { metrics: MetricsSettings }) {
  const { t } = useLingui();
  const settings = useSettings();
  const address = `${window.location.origin}${metrics.path}`;
  return (
    <Panel aria-labelledby="monitoring" className="gap-4">
      <h2 id="monitoring" className="m-0 text-xl">
        <Trans>Monitoring</Trans>
      </h2>
      <p className="m-0">
        <Trans>
          Numbers about requests, errors, delays and cost for a monitoring tool of your own, such as
          Prometheus or Grafana. They hold no text and no audio, and go to nobody else.
        </Trans>
      </p>
      {settings.canChange ? (
        <Switch
          isSelected={metrics.enabled}
          isDisabled={settings.busy}
          onChange={(on) => void settings.save([{ op: 'metrics', on }])}
        >
          <Trans>Let my monitoring tool read them</Trans>
        </Switch>
      ) : settings.read && !metrics.enabled ? (
        <CodeBlock label={t`In config.toml`} code={'[metrics]\nenabled = true'} />
      ) : null}
      {metrics.enabled ? (
        <>
          <CodeBlock label={t`Address for the tool`} code={address} />
          <p className="m-0 text-sm text-text-2">
            {metrics.key == null ? (
              <Trans>
                Only programs on the gateway’s computer can read them. For a tool on another
                computer, make a key with <code>speakmux metrics key</code>.
              </Trans>
            ) : (
              <Trans>
                Whoever reads them needs the key made for it. An app’s key does not work.
              </Trans>
            )}
          </p>
          {metrics.otlp ? <SentTo otlp={metrics.otlp} /> : null}
        </>
      ) : null}
      <SettingsOutcome settings={settings} />
    </Panel>
  );
}

/** Where the numbers are sent over OpenTelemetry, and how that went last. */
function SentTo({ otlp }: { otlp: NonNullable<MetricsSettings['otlp']> }) {
  return (
    <>
      <p className="m-0 break-words text-sm">
        <Trans>
          Also sent to <code>{otlp.endpoint}</code> every {otlp.interval_seconds} seconds.
        </Trans>{' '}
        {otlp.arrived_at != null ? (
          <Trans>They last arrived at {timeOfDay(otlp.arrived_at)}.</Trans>
        ) : null}
      </p>
      {otlp.problem != null ? (
        <Notice tone="warn" title={<Trans>The last sending did not arrive</Trans>}>
          <span lang="en" translate="no">
            {otlp.problem}
          </span>
        </Notice>
      ) : null}
    </>
  );
}

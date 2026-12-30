/**
 * The usage counts for the speakmux project: everything that would be sent,
 * shown before it is turned on, and the last report that was. The page shows
 * this only in a version that has an address to send to.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import type { TelemetrySettings } from '../../api/admin';
import { moment } from '../../i18n/format';
import { CodeBlock } from '../../ui/CodeBlock';
import { Disclosure } from '../../ui/Disclosure';
import { Notice } from '../../ui/Notice';
import { Panel } from '../../ui/Panel';
import { Switch } from '../../ui/Switch';
import { SettingsOutcome, useSettings } from '../settings/useSettings';

export function UsageCounts({ telemetry }: { telemetry: TelemetrySettings }) {
  const { t } = useLingui();
  const settings = useSettings();
  const { enabled, held, report, sent } = telemetry;
  return (
    <Panel aria-labelledby="usage-counts" className="gap-4">
      <h2 id="usage-counts" className="m-0 text-xl">
        <Trans>Tell the project that you use speakmux</Trans>
      </h2>
      <p className="m-0">
        <Trans>
          One small report a week helps its developers decide what to work on. It holds no text,
          audio, key, name or address, and no number that stays the same.
        </Trans>
      </p>
      <CodeBlock
        label={t`Everything it says, with your last seven days`}
        code={JSON.stringify(report, null, 2)}
      />
      {settings.canChange ? (
        <Switch
          isSelected={enabled}
          isDisabled={settings.busy || (held != null && !enabled)}
          onChange={(on) => void settings.save([{ op: 'telemetry', on }])}
        >
          <Trans>Send it once a week</Trans>
        </Switch>
      ) : settings.read && !enabled ? (
        <CodeBlock label={t`In config.toml`} code={'[telemetry]\nenabled = true'} />
      ) : null}
      <p className="m-0 text-sm text-text-2">
        <Trans>
          You can turn it off at any time. A report that was counted cannot be taken out, because
          nothing says that it was yours.
        </Trans>
      </p>
      {held != null ? <Held reason={held} /> : null}
      {sent ? (
        <Disclosure title={<Trans>The last one, sent {moment(sent.at)}</Trans>}>
          <CodeBlock label={t`What was sent`} code={sent.report} />
        </Disclosure>
      ) : null}
      <SettingsOutcome settings={settings} />
    </Panel>
  );
}

/** Why no report is sent, whatever the switch says. */
function Held({ reason }: { reason: string }) {
  return (
    <Notice tone="info" title={<Trans>Nothing is sent now</Trans>}>
      {reason === 'do_not_track' ? (
        <Trans>DO_NOT_TRACK is set where the gateway runs, and that keeps it off.</Trans>
      ) : (
        <Trans>
          The report is made from the usage log, which is off or keeps fewer than 14 days.
        </Trans>
      )}
    </Notice>
  );
}

/**
 * What apps reach of a service's own API: nothing, its speech endpoints or
 * every address of it. It is off until it is chosen here, and an app's key
 * needs leave as well, under Access keys.
 */
import type { MessageDescriptor } from '@lingui/core';
import { msg } from '@lingui/core/macro';
import { Trans, useLingui } from '@lingui/react/macro';
import { useState } from 'react';
import type { Service } from '../../api/admin';
import { serviceName } from '../../api/names';
import { Button } from '../../ui/Button';
import { Dialog } from '../../ui/Dialog';
import { Notice } from '../../ui/Notice';
import { SegmentedControl } from '../../ui/SegmentedControl';
import { Refused, type Settings } from '../settings/useSettings';

type Reach = Service['passthrough'];

/** What `reach` lets an app call, for the card of a service. */
export function reachText(reach: Reach): MessageDescriptor {
  return reach === 'all' ? msg`Every address, with your key` : msg`Speech endpoints`;
}

/** Chooses what apps reach of the own API of `service`. */
export function PassThrough({
  service,
  settings,
  onClose,
}: {
  service: Service;
  settings: Settings;
  onClose: () => void;
}) {
  const { t } = useLingui();
  const [reach, setReach] = useState<Reach>(service.passthrough);
  const shown = service.display_name ?? serviceName(service.name);
  return (
    <Dialog title={<Trans>Pass-through to {shown}</Trans>} isOpen onOpenChange={onClose}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (reach === service.passthrough) return onClose();
          void settings
            .save([{ op: 'service_passthrough', service: service.name, passthrough: reach }])
            .then((saved) => {
              if (saved) onClose();
            });
        }}
      >
        <p className="text-text-2">
          <Trans>
            An app can send a request in the service&apos;s own form, for what speakmux has no
            option for. The gateway puts your key in place of the app&apos;s.
          </Trans>
        </p>
        <SegmentedControl<Reach>
          label={t`What apps reach`}
          showLabel
          value={reach}
          onChange={setReach}
          segments={[
            { id: 'off', label: t`Nothing` },
            { id: 'speech', label: t`Speech` },
            { id: 'all', label: t`Everything` },
          ]}
        />
        {reach === 'off' ? null : (
          <p className="break-all text-sm text-text-2">
            <Trans>
              At <code>{`/passthrough/${service.name}/`}</code> and the path of the service&apos;s
              own API. Then let the key of an app use it, under Access keys.
            </Trans>
          </p>
        )}
        {reach === 'speech' && service.kind === 'gemini' ? (
          <Notice tone="info">
            <Trans>
              Gemini makes speech and text at the same addresses, so an app can also chat with its
              models on your account.
            </Trans>
          </Notice>
        ) : null}
        {reach === 'all' ? (
          <Notice tone="warn" title={t`This opens your whole account`}>
            <Trans>
              An app can call every address of the service with your key, also those that change or
              delete what your account holds.
            </Trans>
          </Notice>
        ) : null}
        <Refused settings={settings} />
        <div className="flex justify-end gap-2">
          <Button variant="quiet" onPress={onClose}>
            <Trans>Cancel</Trans>
          </Button>
          <Button variant="primary" type="submit" isDisabled={settings.busy}>
            <Trans>Save</Trans>
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

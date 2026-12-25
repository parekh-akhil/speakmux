/**
 * Access keys: one key for each app that calls the gateway. A key is shown
 * once, when it is made, and lives only in that dialog; the page lists each
 * key by its name and last four characters, with when it was made and last
 * used, a switch to turn it off (with Undo), Rename and Delete. Once a
 * service lets apps reach its own API, each key has a switch for that. While keys
 * are not required, any app on this computer is served without one, and
 * the page offers to require them.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { KeyRound, Plus, TriangleAlert } from 'lucide-react';
import { useState } from 'react';
import {
  type AccessKeyItem,
  type AccessKeyList,
  type MadeKey,
  accessKeysQuery,
  deleteAccessKey,
  editAccessKey,
  makeAccessKey,
  servicesQuery,
  useSignedIn,
} from '../../api/admin';
import { GatewayError } from '../../api/gateway';
import { useTitle } from '../../app/useTitle';
import { moment, shortDay } from '../../i18n/format';
import { Badge } from '../../ui/Badge';
import { Button } from '../../ui/Button';
import { CopyButton } from '../../ui/CopyButton';
import { Dialog } from '../../ui/Dialog';
import { EmptyState } from '../../ui/EmptyState';
import { TextField } from '../../ui/Field';
import { Notice } from '../../ui/Notice';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { Switch } from '../../ui/Switch';
import { type Settings, SettingsOutcome, useSettings } from '../settings/useSettings';
import { LoadState } from '../shared/LoadState';

/** The most characters of a name, as the gateway takes them. */
const MAX_NAME = 60;

/** A change the page can take back, shown with Undo. */
interface Undoable {
  text: string;
  undo: () => Promise<unknown>;
}

export function AccessKeysPage() {
  const { t } = useLingui();
  useTitle(t`Access keys`);
  const signedIn = useSignedIn();
  const keys = useQuery({ ...accessKeysQuery, enabled: signedIn });
  const services = useQuery({ ...servicesQuery, enabled: signedIn });
  const passes = services.data?.some((service) => service.passthrough !== 'off') ?? false;
  const settings = useSettings();
  const [making, setMaking] = useState(false);
  const [last, setLast] = useState<Undoable | null>(null);
  return (
    <>
      <PageHeader
        area="services"
        icon={<KeyRound className="size-7" />}
        title={<Trans>Access keys</Trans>}
        action={
          <Button variant="primary" onPress={() => setMaking(true)}>
            <Plus aria-hidden="true" className="size-4" />
            <Trans>Make a key</Trans>
          </Button>
        }
      >
        <Trans>
          Give each app its own key, so you can see what it does and turn it off on its own.
        </Trans>
      </PageHeader>
      <SettingsOutcome settings={settings} />
      {last ? <UndoNotice change={last} onDone={() => setLast(null)} /> : null}
      <LoadState query={keys}>
        {(list) => (
          <>
            <Required list={list} settings={settings} />
            {list.keys.length === 0 ? (
              <EmptyState icon={<KeyRound className="size-8" />} title={<Trans>No keys yet</Trans>}>
                <p>
                  <Trans>
                    Make one for each app that calls the gateway, such as a website or a script.
                  </Trans>
                </p>
              </EmptyState>
            ) : (
              <ul className="m-0 grid list-none gap-4 p-0">
                {list.keys.map((key) => (
                  <li key={key.id}>
                    <KeyCard accessKey={key} passes={passes} onChanged={setLast} />
                  </li>
                ))}
              </ul>
            )}
            {list.file_keys.length > 0 ? <FileKeys references={list.file_keys} /> : null}
          </>
        )}
      </LoadState>
      {making ? (
        <MakeKey
          taken={keys.data?.keys.map((key) => key.name) ?? []}
          onClose={() => setMaking(false)}
        />
      ) : null}
    </>
  );
}

/** Whether apps need a key, and the switch that changes it. */
function Required({ list, settings }: { list: AccessKeyList; settings: Settings }) {
  const { t } = useLingui();
  const on = list.keys.filter((key) => key.on).length + list.file_keys.length;
  const locked = list.required && !list.may_turn_off;
  return (
    <Panel aria-labelledby="require-keys" className="gap-3">
      <h2 id="require-keys" className="m-0 text-xl">
        <Trans>Who can use the gateway</Trans>
      </h2>
      {list.required ? (
        <p className="text-text-2">
          <Trans>Every app needs one of these keys. A request without one is refused.</Trans>
        </p>
      ) : (
        <p className="text-text-2">
          <Trans>
            Keys are not required yet, so any app on this computer can use the gateway without one.
            Make a key for each app first, then require them.
          </Trans>
        </p>
      )}
      {settings.canChange && !locked ? (
        <Switch
          isSelected={list.required}
          isDisabled={settings.busy}
          onChange={(required) => void settings.save([{ op: 'require_keys', on: required }])}
        >
          <Trans>Require a key from apps</Trans>
        </Switch>
      ) : null}
      {locked ? (
        <p className="text-sm text-text-2">
          <Trans>The gateway listens on a network address, so keys are always required.</Trans>
        </p>
      ) : null}
      {list.required && on === 0 ? (
        <Notice tone="warn" title={t`No app can use the gateway yet`}>
          <Trans>Make a key, and give it to the app as its API key.</Trans>
        </Notice>
      ) : null}
    </Panel>
  );
}

/** One key: its name, last four characters, when made and last used. */
function KeyCard({
  accessKey: key,
  passes,
  onChanged,
}: {
  accessKey: AccessKeyItem;
  /** Whether a service lets apps reach its own API. */
  passes: boolean;
  onChanged: (change: Undoable) => void;
}) {
  const { t } = useLingui();
  const client = useQueryClient();
  const [dialog, setDialog] = useState<'rename' | 'delete' | null>(null);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  const headingId = `key-${key.id}`;
  const refresh = () => client.invalidateQueries({ queryKey: ['admin'] });
  const change = async (edit: { on?: boolean; pass_through?: boolean }) => {
    setBusy(true);
    setFailed(null);
    try {
      await editAccessKey(key.id, edit);
      if (edit.on === false) {
        onChanged({
          text: t`${key.name} is off. Apps that use it are refused.`,
          undo: () => editAccessKey(key.id, { on: true }),
        });
      }
    } catch (error) {
      setFailed(message(error));
    } finally {
      await refresh();
      setBusy(false);
    }
  };
  return (
    <Panel aria-labelledby={headingId} className="gap-3">
      <div className="flex flex-wrap items-center gap-3">
        <KeyRound aria-hidden="true" className="size-5 text-text-2" />
        <h3 id={headingId} className="m-0 text-lg">
          {key.name}
        </h3>
        <span className="text-sm text-text-2" aria-label={t`ending in ${key.last_four}`}>
          smx_…{key.last_four}
        </span>
        {key.on ? null : <Badge tone="neutral">{t`Off`}</Badge>}
      </div>
      <p className="text-sm text-text-2">
        {key.last_used_at == null ? (
          <Trans>Made {shortDay(key.created_at)}, never used</Trans>
        ) : (
          <Trans>
            Made {shortDay(key.created_at)}, last used {moment(key.last_used_at)}
          </Trans>
        )}
      </p>
      <div className="flex flex-wrap items-center gap-2">
        <Switch isSelected={key.on} isDisabled={busy} onChange={(on) => void change({ on })}>
          <Trans>On</Trans>
        </Switch>
        {passes || key.pass_through ? (
          <Switch
            isSelected={key.pass_through}
            isDisabled={busy}
            onChange={(pass_through) => void change({ pass_through })}
          >
            <Trans>May use pass-through</Trans>
          </Switch>
        ) : null}
        <Button variant="quiet" onPress={() => setDialog('rename')}>
          <Trans>Rename</Trans>
        </Button>
        <Button variant="danger" onPress={() => setDialog('delete')}>
          <Trans>Delete</Trans>
        </Button>
      </div>
      {failed ? <Notice tone="bad">{failed}</Notice> : null}
      {dialog === 'rename' ? <Rename accessKey={key} onClose={() => setDialog(null)} /> : null}
      {dialog === 'delete' ? <Delete accessKey={key} onClose={() => setDialog(null)} /> : null}
    </Panel>
  );
}

/** The last change that can be taken back, with Undo. */
function UndoNotice({ change, onDone }: { change: Undoable; onDone: () => void }) {
  const client = useQueryClient();
  const [busy, setBusy] = useState(false);
  return (
    <Notice
      tone="ok"
      action={
        <Button
          variant="secondary"
          isDisabled={busy}
          onPress={() => {
            setBusy(true);
            void change
              .undo()
              .finally(() => client.invalidateQueries({ queryKey: ['admin'] }))
              .finally(onDone);
          }}
        >
          <Trans>Undo</Trans>
        </Button>
      }
    >
      {change.text}
    </Notice>
  );
}

/** Makes a key, then shows it once with Copy. */
function MakeKey({ taken, onClose }: { taken: string[]; onClose: () => void }) {
  const { t } = useLingui();
  const client = useQueryClient();
  const [name, setName] = useState('');
  const [made, setMade] = useState<MadeKey | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const trimmed = name.trim();
  const clash = taken.some((other) => other.toLowerCase() === trimmed.toLowerCase());
  const close = () => {
    // The key leaves memory with the dialog.
    setMade(null);
    onClose();
  };
  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      setMade(await makeAccessKey(trimmed));
      await client.invalidateQueries({ queryKey: ['admin'] });
    } catch (failure) {
      setError(message(failure));
    } finally {
      setBusy(false);
    }
  };
  if (made) {
    return (
      <Dialog
        title={<Trans>The key for {made.key.name}</Trans>}
        isOpen
        onOpenChange={close}
        isDismissable={false}
      >
        <Notice tone="warn" title={t`Copy it now`}>
          <Trans>
            It is shown only this once. If it is lost, make a new key and delete this one.
          </Trans>
        </Notice>
        <code
          data-testid="new-key"
          className="break-all rounded-xl bg-subtle px-3.5 py-2.5 text-base shadow-well"
        >
          {made.secret}
        </code>
        <p className="text-sm text-text-2">
          <Trans>
            Give it to the app as its API key, with the address on Home under Connect an app.
          </Trans>
        </p>
        <div className="flex flex-wrap justify-end gap-2">
          <CopyButton text={made.secret} label={t`Copy the key`} copiedLabel={t`Key copied`} />
          <Button variant="primary" onPress={close}>
            <Trans>Done</Trans>
          </Button>
        </div>
      </Dialog>
    );
  }
  return (
    <Dialog title={<Trans>Make a key</Trans>} isOpen onOpenChange={close}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (trimmed === '' || clash) return;
          void submit();
        }}
      >
        <TextField
          label={t`Which app is it for?`}
          value={name}
          onChange={setName}
          maxLength={MAX_NAME}
          isRequired
          autoFocus
          hint={<Trans>Activity shows this name next to the app's requests.</Trans>}
          errorMessage={clash ? t`Another key has this name.` : undefined}
          isInvalid={clash}
        />
        {error ? <Notice tone="bad">{error}</Notice> : null}
        <div className="flex justify-end gap-2">
          <Button variant="quiet" onPress={close}>
            <Trans>Cancel</Trans>
          </Button>
          <Button variant="primary" type="submit" isDisabled={busy || trimmed === '' || clash}>
            <Trans>Make the key</Trans>
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

function Rename({ accessKey: key, onClose }: { accessKey: AccessKeyItem; onClose: () => void }) {
  const { t } = useLingui();
  const client = useQueryClient();
  const [name, setName] = useState(key.name);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const trimmed = name.trim();
  return (
    <Dialog title={<Trans>Rename {key.name}</Trans>} isOpen onOpenChange={onClose}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (trimmed === '') return;
          setBusy(true);
          void editAccessKey(key.id, { name: trimmed })
            .then(async () => {
              await client.invalidateQueries({ queryKey: ['admin'] });
              onClose();
            })
            .catch((failure: unknown) => setError(message(failure)))
            .finally(() => setBusy(false));
        }}
      >
        <TextField
          label={t`Name`}
          value={name}
          onChange={setName}
          maxLength={MAX_NAME}
          isRequired
          hint={<Trans>Activity shows the new name for the app's earlier requests too.</Trans>}
        />
        {error ? <Notice tone="bad">{error}</Notice> : null}
        <div className="flex justify-end gap-2">
          <Button variant="quiet" onPress={onClose}>
            <Trans>Cancel</Trans>
          </Button>
          <Button variant="primary" type="submit" isDisabled={busy || trimmed === ''}>
            <Trans>Save</Trans>
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

function Delete({ accessKey: key, onClose }: { accessKey: AccessKeyItem; onClose: () => void }) {
  const client = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  return (
    <Dialog title={<Trans>Delete the key for {key.name}?</Trans>} isOpen onOpenChange={onClose}>
      <p className="flex gap-2">
        <TriangleAlert aria-hidden="true" className="mt-1 size-4 shrink-0 text-warn" />
        <span>
          <Trans>
            The app is refused from its next request on, and this cannot be undone. Turn the key off
            instead if the app may come back.
          </Trans>
        </span>
      </p>
      {error ? <Notice tone="bad">{error}</Notice> : null}
      <div className="flex justify-end gap-2">
        <Button variant="quiet" onPress={onClose}>
          <Trans>Cancel</Trans>
        </Button>
        <Button
          variant="danger"
          isDisabled={busy}
          onPress={() => {
            setBusy(true);
            void deleteAccessKey(key.id)
              .then(async () => {
                await client.invalidateQueries({ queryKey: ['admin'] });
                onClose();
              })
              .catch((failure: unknown) => setError(message(failure)))
              .finally(() => setBusy(false));
          }}
        >
          <Trans>Delete</Trans>
        </Button>
      </div>
    </Dialog>
  );
}

/** The keys of the settings file, which are changed there. */
function FileKeys({ references }: { references: string[] }) {
  return (
    <Panel aria-labelledby="file-keys" className="gap-3">
      <h2 id="file-keys" className="m-0 text-xl">
        <Trans>Keys in the settings file</Trans>
      </h2>
      <p className="text-text-2">
        <Trans>
          These keep working. They are changed in config.toml, under [server.auth], and show in
          Activity by the name of their variable.
        </Trans>
      </p>
      <ul className="m-0 flex list-none flex-wrap gap-2 p-0">
        {references.map((reference) => (
          <li key={reference}>
            <code className="rounded-lg bg-subtle px-2 py-1 text-sm">{reference}</code>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

/** What a failed call says, for the page. */
function message(error: unknown): string {
  return error instanceof GatewayError ? error.message : String(error);
}

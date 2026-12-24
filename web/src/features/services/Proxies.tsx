/**
 * The outbound proxies: what the services are called through. A proxy is
 * added with its address and, when it asks for one, a user name and a
 * password, which the page never shows again. The panel chooses what every
 * service is called through; a service, or one of its keys, can have another
 * way of its own.
 */
import type { MessageDescriptor } from '@lingui/core';
import { msg } from '@lingui/core/macro';
import { Trans, useLingui } from '@lingui/react/macro';
import { Plus } from 'lucide-react';
import { useState } from 'react';
import type { Change, ProxyItem, ProxySettings, Service } from '../../api/admin';
import { serviceName } from '../../api/names';
import { Badge } from '../../ui/Badge';
import { Button } from '../../ui/Button';
import { Dialog } from '../../ui/Dialog';
import { TextField } from '../../ui/Field';
import { Panel } from '../../ui/Panel';
import { SegmentedControl } from '../../ui/SegmentedControl';
import { Select } from '../../ui/Select';
import {
  KeyFields,
  type KeyDraft,
  isComplete,
  keyBody,
  suggestedName,
} from '../settings/KeyFields';
import { Refused, type Settings } from '../settings/useSettings';

/** What the settings file writes for no proxy at all. */
const DIRECT = 'direct';

/** The option that names no proxy. No proxy has this name: it has a space. */
const USUAL = 'as usual';

/** A name a proxy may have in the file. */
const PROXY_NAME = /^[a-z0-9_-]{1,64}$/;

/** The most characters of a user name, as SOCKS5 has room for them. */
const MAX_USERNAME = 255;

/** The way `proxy` names, in words: `through office`, or `directly`. */
export function wayOf(proxy: string): MessageDescriptor {
  return proxy === DIRECT ? msg`directly` : msg`through ${proxy}`;
}

/** Whether `text` reads as the address of a proxy, with no name or password. */
function isProxyAddress(text: string): boolean {
  try {
    const url = new URL(text.trim());
    return (
      ['http:', 'https:', 'socks5:'].includes(url.protocol) &&
      url.host !== '' &&
      url.username === '' &&
      url.password === ''
    );
  } catch {
    return false;
  }
}

/** Picks a proxy, no proxy, or the usual way, which is `null`. */
export function ProxySelect({
  label,
  value,
  onChange,
  proxies,
  usual,
  usualDetail,
  isDisabled,
}: {
  label: string;
  value: string | null;
  onChange: (proxy: string | null) => void;
  proxies: string[];
  /** What it is called when no proxy is named. */
  usual: string;
  usualDetail?: string;
  isDisabled?: boolean;
}) {
  const { t } = useLingui();
  return (
    <Select
      label={label}
      value={value ?? USUAL}
      onChange={(id) => onChange(id === USUAL ? null : id)}
      isDisabled={isDisabled}
      options={[
        { id: USUAL, label: usual, ...(usualDetail ? { detail: usualDetail } : {}) },
        { id: DIRECT, label: t`Directly`, detail: t`Without any proxy` },
        ...proxies.map((proxy) => ({ id: proxy, label: t`Through ${proxy}` })),
      ]}
    />
  );
}

/** The proxies, and what every service is called through. */
export function ProxiesPanel({
  proxies: { proxies, network = null, environment },
  settings,
}: {
  proxies: ProxySettings;
  settings: Settings;
}) {
  const { t } = useLingui();
  const [adding, setAdding] = useState(false);
  const variables = environment.join(', ');
  const ofEnvironment =
    environment.length > 0
      ? t`Through the proxy that ${variables} names`
      : t`Directly, while the gateway's environment names no proxy`;
  return (
    <Panel aria-labelledby="proxies" className="gap-4">
      <div className="flex flex-col gap-1">
        <h2 id="proxies" className="m-0 text-xl">
          <Trans>Proxies</Trans>
        </h2>
        <p className="text-text-2">
          <Trans>
            For a network that lets nothing out directly, or to reach a service from another
            address.
          </Trans>
        </p>
      </div>
      {settings.canChange && (proxies.length > 0 || network !== null) ? (
        <ProxySelect
          label={t`Call every service`}
          value={network}
          onChange={(proxy) => void settings.save([{ op: 'network_proxy', proxy }])}
          proxies={proxies.map((proxy) => proxy.name)}
          usual={t`As the environment says`}
          usualDetail={ofEnvironment}
          isDisabled={settings.busy}
        />
      ) : (
        <p>
          <Trans>Every service is called</Trans>{' '}
          {network === null && environment.length === 0 ? (
            <strong>{t`directly`}</strong>
          ) : (
            <strong>
              {network === null ? t`through the proxy that ${variables} names` : t(wayOf(network))}
            </strong>
          )}
          .
        </p>
      )}
      {network !== null && network !== DIRECT ? (
        <p className="text-sm text-text-2">
          <Trans>
            A server on this computer is still called directly, unless you choose a proxy for it.
          </Trans>
        </p>
      ) : null}
      {proxies.length > 0 ? (
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {proxies.map((proxy) => (
            <li key={proxy.name}>
              <ProxyRow proxy={proxy} settings={settings} />
            </li>
          ))}
        </ul>
      ) : null}
      {settings.canChange ? (
        <div>
          <Button
            onPress={() => {
              settings.dismiss();
              setAdding(true);
            }}
          >
            <Plus aria-hidden="true" className="size-4" />
            <Trans>Add a proxy</Trans>
          </Button>
        </div>
      ) : null}
      {adding ? (
        <EditProxy
          proxy={null}
          taken={proxies.map((proxy) => proxy.name)}
          settings={settings}
          onClose={() => setAdding(false)}
        />
      ) : null}
    </Panel>
  );
}

function ProxyRow({ proxy, settings }: { proxy: ProxyItem; settings: Settings }) {
  const { t } = useLingui();
  const [dialog, setDialog] = useState<'change' | 'remove' | null>(null);
  const open = (which: 'change' | 'remove') => {
    settings.dismiss();
    setDialog(which);
  };
  return (
    <div className="flex flex-col gap-2 rounded-2xl bg-subtle p-3">
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="m-0 text-base">{proxy.name}</h3>
        <code className="break-all text-sm">{proxy.url}</code>
        {proxy.password_in_clear ? <Badge tone="warn">{t`Password sent unencrypted`}</Badge> : null}
      </div>
      <p className="text-sm text-text-2">
        {proxy.password != null ? (
          <Trans>Asks for a user name and a password, which the gateway has</Trans>
        ) : proxy.has_username ? (
          <Trans>Asks for a user name, which the gateway has</Trans>
        ) : (
          <Trans>Asks for no user name</Trans>
        )}
      </p>
      {settings.canChange ? (
        <div className="flex flex-wrap gap-2">
          <Button
            variant="quiet"
            aria-label={t`Change ${proxy.name}`}
            onPress={() => open('change')}
          >
            <Trans>Change</Trans>
          </Button>
          <Button
            variant="danger"
            aria-label={t`Remove ${proxy.name}`}
            onPress={() => open('remove')}
          >
            <Trans>Remove</Trans>
          </Button>
        </div>
      ) : null}
      {dialog === 'change' ? (
        <EditProxy proxy={proxy} taken={[]} settings={settings} onClose={() => setDialog(null)} />
      ) : null}
      {dialog === 'remove' ? (
        <RemoveProxy proxy={proxy} settings={settings} onClose={() => setDialog(null)} />
      ) : null}
    </div>
  );
}

/** What happens to the user name and the password of a proxy. */
type SignIn = 'keep' | 'none' | 'set';

/** Adds a proxy, or changes the address and the sign-in of `proxy`. */
function EditProxy({
  proxy,
  taken,
  settings,
  onClose,
}: {
  proxy: ProxyItem | null;
  taken: string[];
  settings: Settings;
  onClose: () => void;
}) {
  const { t } = useLingui();
  const [name, setName] = useState(proxy?.name ?? '');
  const [url, setUrl] = useState(proxy?.url ?? '');
  const [signIn, setSignIn] = useState<SignIn>(proxy?.has_username ? 'keep' : 'none');
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState<KeyDraft>({ source: 'paste', value: '', name: '' });
  /** The name of the password follows that of the proxy until it is typed. */
  const suggested = suggestedName(
    name === '' ? 'proxy' : name,
    proxy?.password ? [proxy.password.replace(/^\w+:/, '')] : [],
    'PROXY_PASSWORD',
  );
  const draft = password.name === '' ? { ...password, name: suggested } : password;
  const hasPassword = draft.source === 'env' ? password.name !== '' : draft.value.trim() !== '';
  const nameReady = proxy !== null || (PROXY_NAME.test(name) && !taken.includes(name));
  const ready =
    nameReady &&
    isProxyAddress(url) &&
    (signIn !== 'set' || (username.trim() !== '' && (!hasPassword || isComplete(draft))));

  const asked = {
    username: signIn === 'set' ? username.trim() : null,
    password: signIn === 'set' && hasPassword ? keyBody(draft) : null,
  };
  const changes: Change[] =
    proxy === null
      ? [{ op: 'add_proxy', name, url: url.trim(), ...asked }]
      : [
          ...(url.trim() === proxy.url
            ? []
            : [{ op: 'proxy_address' as const, name: proxy.name, url: url.trim() }]),
          ...(signIn === 'keep' || (signIn === 'none' && !proxy.has_username)
            ? []
            : [{ op: 'proxy_sign_in' as const, name: proxy.name, ...asked }]),
        ];
  return (
    <Dialog
      title={proxy === null ? <Trans>Add a proxy</Trans> : <Trans>Change {proxy.name}</Trans>}
      isOpen
      onOpenChange={onClose}
    >
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (!ready) return;
          if (changes.length === 0) return onClose();
          void settings.save(changes).then((saved) => {
            if (saved) onClose();
          });
        }}
      >
        {proxy === null ? (
          <TextField
            label={t`Name`}
            value={name}
            onChange={setName}
            placeholder="office"
            isInvalid={name !== '' && !nameReady}
            errorMessage={
              taken.includes(name)
                ? t`Another proxy has this name.`
                : t`Use lowercase letters, digits, _ and -.`
            }
          />
        ) : null}
        <TextField
          label={t`Address`}
          value={url}
          onChange={setUrl}
          placeholder="http://proxy.example:3128"
          isInvalid={url !== '' && !isProxyAddress(url)}
          errorMessage={t`Start with http://, https:// or socks5://, then the host and port, without a user name or password.`}
        />
        <SegmentedControl<SignIn>
          label={t`What it asks for`}
          showLabel
          value={signIn}
          onChange={setSignIn}
          segments={[
            ...(proxy?.has_username ? [{ id: 'keep' as const, label: t`As it is` }] : []),
            { id: 'none', label: t`Nothing` },
            { id: 'set', label: t`User name and password` },
          ]}
        />
        {signIn === 'set' ? (
          <>
            <TextField
              label={t`User name`}
              value={username}
              onChange={setUsername}
              maxLength={MAX_USERNAME}
              autoComplete="off"
              spellCheck="false"
            />
            <KeyFields draft={draft} onChange={setPassword} isPassword />
          </>
        ) : null}
        {proxy === null ? (
          <p className="text-sm text-text-2">
            <Trans>Nothing goes through it until you choose it for a service or for all.</Trans>
          </p>
        ) : null}
        <Refused settings={settings} />
        <div className="flex justify-end gap-2">
          <Button variant="quiet" onPress={onClose}>
            <Trans>Cancel</Trans>
          </Button>
          <Button variant="primary" type="submit" isDisabled={!ready || settings.busy}>
            {proxy === null ? <Trans>Add the proxy</Trans> : <Trans>Save</Trans>}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

function RemoveProxy({
  proxy,
  settings,
  onClose,
}: {
  proxy: ProxyItem;
  settings: Settings;
  onClose: () => void;
}) {
  return (
    <Dialog title={<Trans>Remove {proxy.name}?</Trans>} isOpen onOpenChange={onClose}>
      <p>
        <Trans>A service that is called through it has to change first. Undo brings it back.</Trans>
      </p>
      <Refused settings={settings} />
      <div className="flex justify-end gap-2">
        <Button variant="quiet" onPress={onClose}>
          <Trans>Cancel</Trans>
        </Button>
        <Button
          variant="danger"
          isDisabled={settings.busy}
          onPress={() =>
            void settings.save([{ op: 'remove_proxy', name: proxy.name }]).then((saved) => {
              if (saved) onClose();
            })
          }
        >
          <Trans>Remove</Trans>
        </Button>
      </div>
    </Dialog>
  );
}

/** Chooses what a service is called through, and each of its keys. */
export function ServiceProxy({
  service,
  proxies,
  settings,
  onClose,
}: {
  service: Service;
  proxies: string[];
  settings: Settings;
  onClose: () => void;
}) {
  const { t } = useLingui();
  const keys = service.keys.filter((key) => key.on);
  const [proxy, setProxy] = useState<string | null>(service.proxy ?? null);
  const [ofKeys, setOfKeys] = useState<Record<string, string | null>>(
    Object.fromEntries(keys.map((key) => [key.key, key.proxy ?? null])),
  );
  const changes: Change[] = [
    ...(proxy === (service.proxy ?? null)
      ? []
      : [{ op: 'service_proxy' as const, service: service.name, proxy }]),
    ...keys
      .filter((key) => ofKeys[key.key] !== (key.proxy ?? null))
      .map((key) => ({
        op: 'key_proxy' as const,
        service: service.name,
        key: key.key,
        proxy: ofKeys[key.key] ?? null,
      })),
  ];
  const shown = service.display_name ?? serviceName(service.name);
  return (
    <Dialog title={<Trans>How {shown} is called</Trans>} isOpen onOpenChange={onClose}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (changes.length === 0) return onClose();
          void settings.save(changes).then((saved) => {
            if (saved) onClose();
          });
        }}
      >
        <ProxySelect
          label={t`Call it`}
          value={proxy}
          onChange={setProxy}
          proxies={proxies}
          usual={t`As every other service`}
        />
        {keys.length > 1 || keys.some((key) => key.proxy != null)
          ? keys.map((key) => (
              <ProxySelect
                key={key.key}
                label={t`With the key ${key.name}`}
                value={ofKeys[key.key] ?? null}
                onChange={(chosen) => setOfKeys((before) => ({ ...before, [key.key]: chosen }))}
                proxies={proxies}
                usual={t`As the service`}
              />
            ))
          : null}
        <p className="text-sm text-text-2">
          <Trans>Test a key afterwards: the test goes the same way and costs nothing.</Trans>
        </p>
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

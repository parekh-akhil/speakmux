/**
 * Cloned voices: voices made from a recording of someone who agreed to it.
 * The recording goes to the service that makes the voice, and the gateway
 * keeps only what that service gives back. The page lists each voice by its
 * name with the model that speaks with it, and deletes one after a question.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { AudioLines, Mic, Plus, TriangleAlert } from 'lucide-react';
import { useState } from 'react';
import { Link } from '@tanstack/react-router';
import {
  type ClonedVoice,
  type CloningService,
  clonedVoicesQuery,
  cloneVoice,
  deleteClonedVoice,
  useSignedIn,
} from '../../api/admin';
import { GatewayError } from '../../api/gateway';
import { serviceName } from '../../api/names';
import { useTitle } from '../../app/useTitle';
import { shortDay } from '../../i18n/format';
import { Button } from '../../ui/Button';
import { CopyButton } from '../../ui/CopyButton';
import { Dialog } from '../../ui/Dialog';
import { EmptyState } from '../../ui/EmptyState';
import { TextField } from '../../ui/Field';
import { Notice } from '../../ui/Notice';
import { PageHeader } from '../../ui/PageHeader';
import { Panel } from '../../ui/Panel';
import { Select } from '../../ui/Select';
import { Spinner } from '../../ui/Spinner';
import { Switch } from '../../ui/Switch';
import { ClipPicker, type Clip } from '../listen/ClipPicker';
import { LoadState } from '../shared/LoadState';
import { Player } from '../shared/Player';

/** The most characters of a name, as the gateway takes them. */
const MAX_NAME = 60;

const link = 'font-semibold underline underline-offset-3';

export function VoicesPage() {
  const { t } = useLingui();
  useTitle(t`Cloned voices`);
  const signedIn = useSignedIn();
  const list = useQuery({ ...clonedVoicesQuery, enabled: signedIn });
  const [making, setMaking] = useState(false);
  const [made, setMade] = useState<ClonedVoice | null>(null);
  const able = (list.data?.services.length ?? 0) > 0;
  return (
    <>
      <PageHeader
        area="speak"
        icon={<AudioLines className="size-7" />}
        title={<Trans>Cloned voices</Trans>}
        action={
          able && !making ? (
            <Button
              variant="primary"
              onPress={() => {
                setMade(null);
                setMaking(true);
              }}
            >
              <Plus aria-hidden="true" className="size-4" />
              <Trans>Clone a voice</Trans>
            </Button>
          ) : undefined
        }
      >
        <Trans>Record someone for a few seconds, and let your apps speak in their voice.</Trans>
      </PageHeader>
      {made ? (
        <Notice tone="ok" title={t`${made.name} is ready`}>
          <Trans>
            Hear it on{' '}
            <Link to="/speak" className={link}>
              Speak
            </Link>
            : choose the model {made.model} there, then the voice.
          </Trans>
        </Notice>
      ) : null}
      <LoadState query={list}>
        {({ services, voices }) => (
          <>
            {making ? (
              <MakeVoice
                services={services}
                voices={voices}
                onClose={(voice) => {
                  setMaking(false);
                  setMade(voice);
                }}
              />
            ) : null}
            {voices.length > 0 ? (
              <ul className="m-0 grid list-none gap-4 p-0">
                {voices.map((voice) => (
                  <li key={voice.id}>
                    <VoiceCard voice={voice} onDeleted={() => setMade(null)} />
                  </li>
                ))}
              </ul>
            ) : making ? null : able ? (
              <EmptyState
                icon={<AudioLines className="size-8" />}
                title={<Trans>No cloned voices yet</Trans>}
              >
                <p>
                  <Trans>Clone one from a recording of someone who agreed to it.</Trans>
                </p>
              </EmptyState>
            ) : (
              <EmptyState
                icon={<AudioLines className="size-8" />}
                title={<Trans>None of your services can clone a voice</Trans>}
              >
                <p>
                  <Trans>
                    Gnani can. Add it on{' '}
                    <Link to="/services" className={link}>
                      Services
                    </Link>
                    , then come back.
                  </Trans>
                </p>
              </EmptyState>
            )}
          </>
        )}
      </LoadState>
    </>
  );
}

/** One voice: its name, the model that speaks with it, and Delete. */
function VoiceCard({ voice, onDeleted }: { voice: ClonedVoice; onDeleted: () => void }) {
  const { t } = useLingui();
  const [deleting, setDeleting] = useState(false);
  const headingId = `voice-${voice.id}`;
  return (
    <Panel aria-labelledby={headingId} className="gap-3">
      <h2 id={headingId} className="m-0 text-lg break-words">
        {voice.name}
      </h2>
      <p className="text-sm text-text-2">
        <Trans>
          Made {shortDay(voice.created_at)} with {serviceName(voice.service)}
        </Trans>
      </p>
      {voice.model == null ? (
        <Notice tone="warn">
          <Trans>
            The service {voice.service} is not in the settings any more, so nothing can speak with
            this voice.
          </Trans>
        </Notice>
      ) : (
        <p className="text-sm">
          <Trans>
            In an app, use the model{' '}
            <code className="rounded-lg bg-subtle px-2 py-1 break-all">{voice.model}</code> and this
            name as the voice.
          </Trans>
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        {voice.model == null ? null : (
          <CopyButton text={voice.model} label={t`Copy the model`} copiedLabel={t`Model copied`} />
        )}
        <Button variant="danger" onPress={() => setDeleting(true)}>
          <Trans>Delete</Trans>
        </Button>
      </div>
      {deleting ? (
        <DeleteVoice voice={voice} onClose={() => setDeleting(false)} onDeleted={onDeleted} />
      ) : null}
    </Panel>
  );
}

function DeleteVoice({
  voice,
  onClose,
  onDeleted,
}: {
  voice: ClonedVoice;
  onClose: () => void;
  onDeleted: () => void;
}) {
  const client = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    setBusy(true);
    try {
      await deleteClonedVoice(voice.id);
      onDeleted();
      onClose();
      await client.invalidateQueries();
    } catch (failure) {
      setError(message(failure));
      setBusy(false);
    }
  };
  return (
    <Dialog title={<Trans>Delete the voice {voice.name}?</Trans>} isOpen onOpenChange={onClose}>
      <p className="flex gap-2">
        <TriangleAlert aria-hidden="true" className="mt-1 size-4 shrink-0 text-warn" />
        <span>
          <Trans>
            Apps that name it are refused from their next request on, and this cannot be undone. To
            have it again, you need a recording again.
          </Trans>
        </span>
      </p>
      {error ? <Notice tone="bad">{error}</Notice> : null}
      <div className="flex justify-end gap-2">
        <Button variant="quiet" onPress={onClose}>
          <Trans>Cancel</Trans>
        </Button>
        <Button variant="danger" isDisabled={busy} onPress={() => void submit()}>
          <Trans>Delete</Trans>
        </Button>
      </div>
    </Dialog>
  );
}

/** The recording, the name and the yes of the speaker that make a voice. */
function MakeVoice({
  services,
  voices,
  onClose,
}: {
  services: CloningService[];
  voices: ClonedVoice[];
  onClose: (made: ClonedVoice | null) => void;
}) {
  const { t } = useLingui();
  const client = useQueryClient();
  const [picked, setPicked] = useState<string | null>(null);
  const [clip, setClip] = useState<Clip | null>(null);
  const [name, setName] = useState('');
  const [agreed, setAgreed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const service = services.find((found) => found.name === picked) ?? services[0];
  if (!service) return null;
  const { min_seconds: least, max_seconds: most } = service;
  const maker = serviceName(service.name);
  const formats = service.formats.map((format) => format.toUpperCase()).join(', ');
  const trimmed = name.trim();
  const clash = voices.some(
    (voice) => voice.service === service.name && voice.name.toLowerCase() === trimmed.toLowerCase(),
  );
  const length = clip?.duration ?? null;
  const wrongLength = length !== null && (length < least || length > most);
  const ready = clip !== null && !wrongLength && trimmed !== '' && !clash && agreed;
  const submit = async () => {
    if (!ready || busy) return;
    setBusy(true);
    setError(null);
    try {
      const made = await cloneVoice({
        name: trimmed,
        service: service.name,
        file: clip.blob,
        fileName: clip.blob instanceof File ? clip.blob.name : 'recording.wav',
      });
      onClose(made);
      // The voices of the model on Speak changed too.
      await client.invalidateQueries();
    } catch (failure) {
      setError(message(failure));
      setBusy(false);
    }
  };
  return (
    <Panel aria-labelledby="make-voice" className="area-speak">
      <h2 id="make-voice" className="m-0 text-xl">
        <Trans>Clone a voice</Trans>
      </h2>
      <form
        className="flex flex-col gap-5"
        onSubmit={(event) => {
          event.preventDefault();
          void submit();
        }}
      >
        {services.length > 1 ? (
          <Select
            label={t`Service`}
            value={service.name}
            onChange={setPicked}
            options={services.map((found) => ({ id: found.name, label: serviceName(found.name) }))}
          />
        ) : null}
        <p className="text-text-2">
          <Trans>
            One person, speaking naturally, for {least} to {most} seconds, with no music or other
            voices behind them. {maker} takes these files: {formats}.
          </Trans>
        </p>
        {clip === null ? (
          <ClipPicker onClip={setClip} forVoice />
        ) : (
          <div className="flex flex-col gap-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <p className="m-0 flex items-center gap-2 font-semibold break-all">
                <Mic aria-hidden="true" className="size-5 shrink-0 text-(--area-ink)" />
                {clip.name}
              </p>
              <Button variant="quiet" isDisabled={busy} onPress={() => setClip(null)}>
                <Trans>Use a different recording</Trans>
              </Button>
            </div>
            <Player
              key={clip.name + String(clip.blob.size)}
              area="speak"
              audio={clip.blob}
              name={clip.name}
              duration={clip.duration}
              fileName={clip.name}
            />
            {wrongLength ? (
              <Notice tone="warn" title={t`This recording has the wrong length`}>
                <Trans>
                  It is {Math.round(length * 10) / 10} seconds long, and {maker} takes {least} to{' '}
                  {most} seconds.
                </Trans>
              </Notice>
            ) : null}
          </div>
        )}
        <TextField
          label={t`Name of the voice`}
          value={name}
          onChange={setName}
          maxLength={MAX_NAME}
          isRequired
          hint={<Trans>Apps send this name as the voice.</Trans>}
          errorMessage={clash ? t`Another cloned voice has this name.` : undefined}
          isInvalid={clash}
        />
        <Switch isSelected={agreed} onChange={setAgreed}>
          <Trans>The person in the recording agreed to have their voice cloned</Trans>
        </Switch>
        <p className="text-sm text-text-2">
          <Trans>
            The recording is sent to {maker}, which may charge for it. This gateway does not keep
            the recording, only what {maker} makes of it.
          </Trans>
        </p>
        {error ? (
          <Notice tone="bad" title={t`No voice was made`}>
            {error}
          </Notice>
        ) : null}
        <div className="flex flex-wrap gap-2">
          <Button variant="primary" type="submit" isDisabled={!ready} isPending={busy}>
            {busy ? <Spinner /> : null}
            {busy ? <Trans>Making the voice</Trans> : <Trans>Make the voice</Trans>}
          </Button>
          <Button variant="quiet" isDisabled={busy} onPress={() => onClose(null)}>
            <Trans>Cancel</Trans>
          </Button>
        </div>
      </form>
    </Panel>
  );
}

/** What a failed call says, for the page. */
function message(error: unknown): string {
  return error instanceof GatewayError ? error.message : String(error);
}

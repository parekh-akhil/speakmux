/**
 * The speech models of this computer: which are here, and downloading one
 * after a yes to its licence. The gateway downloads, so a download goes on
 * when the page is closed.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Download } from 'lucide-react';
import { useId, useState } from 'react';
import {
  type LocalModel,
  type LocalModelList,
  downloadLocalModel,
  isComing,
  localModelsQuery,
  removeLocalModel,
} from '../../api/admin';
import { percent, size } from '../../i18n/format';
import { Badge } from '../../ui/Badge';
import { Button } from '../../ui/Button';
import { Dialog } from '../../ui/Dialog';
import { Notice } from '../../ui/Notice';
import { Panel } from '../../ui/Panel';
import { LoadState } from '../shared/LoadState';

/** Runs `call`, then reads the models again, whatever came of it. */
function useModelCall(call: () => Promise<void>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: call,
    onSettled: () => client.invalidateQueries({ queryKey: localModelsQuery.queryKey }),
  });
}

export function LocalModels() {
  const models = useQuery(localModelsQuery);
  return (
    <Panel aria-labelledby="local-models" className="gap-4">
      <div className="flex flex-col gap-1">
        <h2 id="local-models" className="m-0 text-xl">
          <Trans>Models on this computer</Trans>
        </h2>
        <p className="text-text-2">
          <Trans>
            They cost nothing and send nothing anywhere. A model works as soon as it is downloaded.
          </Trans>
        </p>
      </div>
      <LoadState query={models}>{(list) => <Models list={list} />}</LoadState>
    </Panel>
  );
}

function Models({ list }: { list: LocalModelList }) {
  if (!list.built_in) {
    return (
      <Notice tone="warn">
        <Trans>This speakmux was built without speech on this computer, so it can use none.</Trans>
      </Notice>
    );
  }
  const free = list.free_bytes;
  return (
    <>
      <p className="break-all text-sm text-text-2">
        <Trans>
          In <code>{list.folder}</code>
        </Trans>
        {free == null ? null : (
          <>
            {', '}
            <Trans>{size(free)} free</Trans>
          </>
        )}
      </p>
      <ModelGroup
        title={<Trans>Speech to text</Trans>}
        models={list.models.filter((model) => model.side === 'stt')}
        free={free ?? null}
      />
      <ModelGroup
        title={<Trans>Text to speech</Trans>}
        models={list.models.filter((model) => model.side === 'tts')}
        free={free ?? null}
      />
    </>
  );
}

function ModelGroup({
  title,
  models,
  free,
}: {
  title: React.ReactNode;
  models: LocalModel[];
  free: number | null;
}) {
  return (
    <div className="flex flex-col gap-2">
      <h3 className="m-0 text-base">{title}</h3>
      <ul className="m-0 flex list-none flex-col gap-2 p-0">
        {models.map((model) => (
          <li key={model.name}>
            <ModelRow model={model} free={free} />
          </li>
        ))}
      </ul>
    </div>
  );
}

function ModelRow({ model, free }: { model: LocalModel; free: number | null }) {
  const { t } = useLingui();
  const nameId = useId();
  const [dialog, setDialog] = useState<'download' | 'remove' | null>(null);
  const stop = useModelCall(() => removeLocalModel(model.name));
  const coming = isComing(model);
  const isHere = model.state === 'ready' || model.state === 'broken';
  const begun = !coming && !isHere && model.received_bytes > 0;
  return (
    <div
      role="group"
      aria-labelledby={nameId}
      className="flex flex-col gap-2 rounded-2xl bg-subtle p-3"
    >
      <div className="flex flex-wrap items-center gap-2">
        <span id={nameId} className="font-semibold">
          {model.title}
        </span>
        <code className="text-sm text-text-2">{model.name}</code>
        <StateBadge model={model} />
      </div>
      <p className="text-sm">{model.about}</p>
      {coming ? <Progress model={model} /> : null}
      {model.state === 'failed' ? (
        <Notice tone="bad" title={t`The download failed`}>
          {model.problem}
        </Notice>
      ) : null}
      {model.state === 'broken' ? (
        <Notice tone="warn">
          <Trans>A file of it is missing or was changed. Download it again to put it right.</Trans>
        </Notice>
      ) : null}
      {stop.error ? <Notice tone="bad">{stop.error.message}</Notice> : null}
      <div className="flex flex-wrap items-center gap-2">
        {coming ? (
          <Button
            onPress={() => stop.mutate()}
            isDisabled={stop.isPending}
            aria-label={t`Stop the download of ${model.title}`}
          >
            <Trans>Stop</Trans>
          </Button>
        ) : null}
        {!coming && model.state !== 'ready' ? (
          <Button
            onPress={() => setDialog('download')}
            aria-label={begun ? t`Go on with ${model.title}` : t`Download ${model.title}`}
          >
            <Download aria-hidden="true" className="size-4" />
            {begun ? <Trans>Go on</Trans> : <Trans>Download</Trans>}
          </Button>
        ) : null}
        {isHere || begun ? (
          <Button
            variant="danger"
            onPress={() => setDialog('remove')}
            aria-label={t`Remove ${model.title}`}
          >
            <Trans>Remove</Trans>
          </Button>
        ) : null}
        <span className="text-sm text-text-2">
          <Sizes model={model} begun={begun} />
        </span>
      </div>
      {dialog === 'download' ? (
        <DownloadDialog model={model} free={free} onClose={() => setDialog(null)} />
      ) : null}
      {dialog === 'remove' ? <RemoveDialog model={model} onClose={() => setDialog(null)} /> : null}
    </div>
  );
}

/** What it takes, or how much of it an unfinished download brought. */
function Sizes({ model, begun }: { model: LocalModel; begun: boolean }) {
  const download = size(model.download_bytes);
  if (model.state === 'ready') return <Trans>{size(model.disk_bytes)} on the disk</Trans>;
  if (isComing(model)) return null;
  if (begun) {
    return (
      <Trans>
        {size(model.received_bytes)} of {download} are here
      </Trans>
    );
  }
  return <Trans>{download} to download</Trans>;
}

function StateBadge({ model }: { model: LocalModel }) {
  const { t } = useLingui();
  switch (model.state) {
    case 'ready':
      return <Badge tone="ok">{t`Ready`}</Badge>;
    case 'waiting':
      return <Badge tone="info">{t`Waits for another download`}</Badge>;
    case 'downloading':
      return <Badge tone="info">{t`Downloading`}</Badge>;
    case 'unpacking':
      return <Badge tone="info">{t`Unpacking`}</Badge>;
    case 'broken':
      return <Badge tone="warn">{t`Damaged`}</Badge>;
    case 'failed':
    case 'absent':
      return null;
  }
}

/** How far a download is. Its state is said by the badge, so not each step. */
function Progress({ model }: { model: LocalModel }) {
  const { t } = useLingui();
  if (model.state === 'waiting') return null;
  const share = Math.min(model.received_bytes / model.download_bytes, 1);
  const isUnpacking = model.state === 'unpacking';
  return (
    <div className="flex flex-col gap-1">
      <div
        role="progressbar"
        aria-label={t`Download of ${model.title}`}
        aria-valuemin={0}
        aria-valuemax={100}
        {...(isUnpacking ? {} : { 'aria-valuenow': Math.floor(share * 100) })}
        className="h-2 overflow-hidden rounded-full bg-panel"
      >
        <div
          className="h-full rounded-full bg-primary"
          style={{ width: isUnpacking ? '100%' : `${share * 100}%` }}
        />
      </div>
      <p className="text-sm text-text-2">
        {isUnpacking ? (
          <Trans>It is unpacked and checked, which takes a minute or two.</Trans>
        ) : (
          <Trans>
            {percent(share)}, {size(model.received_bytes)} of {size(model.download_bytes)}. It goes
            on when you close this page.
          </Trans>
        )}
      </p>
    </div>
  );
}

/** Shows the licence and what the download takes, and starts it on a yes. */
function DownloadDialog({
  model,
  free,
  onClose,
}: {
  model: LocalModel;
  free: number | null;
  onClose: () => void;
}) {
  const download = useModelCall(() => downloadLocalModel(model));
  const { license } = model;
  return (
    <Dialog title={<Trans>Download {model.title}</Trans>} isOpen onOpenChange={onClose}>
      <p>
        <Trans>
          The download is {size(model.download_bytes)}, and the model takes {size(model.disk_bytes)}{' '}
          on the disk.
        </Trans>{' '}
        {free === null ? null : <Trans>There are {size(free)} free.</Trans>}
      </p>
      {model.memory_bytes == null ? null : (
        <p>
          <Trans>It takes about {size(model.memory_bytes)} of memory while it is used.</Trans>
        </p>
      )}
      <Notice tone="info" title={<Trans>Its licence: {license.name}</Trans>}>
        <p>{license.about}</p>
        <p>
          <a href={license.url} target="_blank" rel="noreferrer">
            <Trans>Read the licence</Trans>
          </a>
        </p>
      </Notice>
      {download.error ? <Notice tone="bad">{download.error.message}</Notice> : null}
      <div className="flex justify-end gap-2">
        <Button variant="quiet" onPress={onClose}>
          <Trans>Cancel</Trans>
        </Button>
        <Button
          variant="primary"
          isDisabled={download.isPending}
          onPress={() => download.mutate(undefined, { onSuccess: onClose })}
        >
          <Trans>Agree and download</Trans>
        </Button>
      </div>
    </Dialog>
  );
}

function RemoveDialog({ model, onClose }: { model: LocalModel; onClose: () => void }) {
  const remove = useModelCall(() => removeLocalModel(model.name));
  return (
    <Dialog title={<Trans>Remove {model.title}?</Trans>} isOpen onOpenChange={onClose}>
      <p>
        <Trans>
          Its files are deleted. A route that names it goes on to its next model, and you can
          download it again.
        </Trans>
      </p>
      {remove.error ? <Notice tone="bad">{remove.error.message}</Notice> : null}
      <div className="flex justify-end gap-2">
        <Button variant="quiet" onPress={onClose}>
          <Trans>Cancel</Trans>
        </Button>
        <Button
          variant="danger"
          isDisabled={remove.isPending}
          onPress={() => remove.mutate(undefined, { onSuccess: onClose })}
        >
          <Trans>Remove</Trans>
        </Button>
      </div>
    </Dialog>
  );
}

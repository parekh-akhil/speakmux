/**
 * Where a clip comes from: the microphone, a file, or a sample. Recording
 * makes a 16 kHz mono WAV in the browser; nothing is sent until the page
 * asks for the words.
 */
import { useEffect, useRef, useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { DropZone, FileTrigger } from 'react-aria-components';
import { FileAudio, Mic, Square, Upload } from 'lucide-react';
import {
  canRecord,
  startRecording,
  type Recording,
  type RecorderProblem,
} from '../../audio/recorder';
import { wavDuration } from '../../audio/wav';
import { clock } from '../../i18n/format';
import { Button } from '../../ui/Button';
import { Notice } from '../../ui/Notice';
import { Select } from '../../ui/Select';
import { SAMPLE_CLIPS, type SampleClip } from './samples';

/** A clip ready to send. */
export interface Clip {
  blob: Blob;
  name: string;
  duration: number | null;
  sample: SampleClip | null;
}

/** The largest file the page sends; the gateway's own limit may be lower. */
const MAX_BYTES = 25 * 1024 * 1024;
const ACCEPTED = ['audio/*', '.wav', '.mp3', '.m4a', '.flac', '.ogg', '.opus', '.webm', '.mp4'];

export function ClipPicker({ onClip }: { onClip: (clip: Clip) => void }) {
  const { t, i18n } = useLingui();
  const [recording, setRecording] = useState<Recording | null>(null);
  const [asking, setAsking] = useState(false);
  const [elapsed, setElapsed] = useState(0);
  const [problem, setProblem] = useState<RecorderProblem | 'too-big' | 'sample' | null>(null);
  const stopRef = useRef<() => void>(() => undefined);

  useEffect(() => {
    if (recording === null) return;
    const started = Date.now();
    const timer = window.setInterval(() => setElapsed((Date.now() - started) / 1000), 250);
    return () => window.clearInterval(timer);
  }, [recording]);

  const live = useRef<Recording | null>(null);
  useEffect(() => {
    live.current = recording;
  }, [recording]);
  // Leaving the page while recording throws the recording away.
  useEffect(() => () => live.current?.cancel(), []);

  const record = async () => {
    setProblem(null);
    setAsking(true);
    try {
      const next = await startRecording(() => stopRef.current());
      setElapsed(0);
      setRecording(next);
    } catch (error) {
      setProblem(error instanceof Error ? (error.message as RecorderProblem) : 'failed');
    } finally {
      setAsking(false);
    }
  };

  const stop = async () => {
    if (recording === null) return;
    const current = recording;
    live.current = null;
    setRecording(null);
    const blob = await current.stop();
    const duration = wavDuration(await blob.arrayBuffer());
    onClip({ blob, name: t`Your recording`, duration, sample: null });
  };
  useEffect(() => {
    stopRef.current = () => void stop();
  });

  const takeFile = async (file: File) => {
    setProblem(null);
    if (file.size > MAX_BYTES) {
      setProblem('too-big');
      return;
    }
    const duration = file.name.toLowerCase().endsWith('.wav')
      ? wavDuration(await file.arrayBuffer())
      : null;
    onClip({ blob: file, name: file.name, duration, sample: null });
  };

  const takeSample = async (id: string) => {
    const sample = SAMPLE_CLIPS.find((clip) => clip.id === id);
    if (!sample) return;
    try {
      const response = await fetch(sample.file);
      if (!response.ok) throw new Error(String(response.status));
      const blob = await response.blob();
      onClip({
        blob,
        name: sample.file.split('/').pop() ?? sample.id,
        duration: wavDuration(await blob.arrayBuffer()),
        sample,
      });
    } catch {
      setProblem('sample');
    }
  };

  if (recording !== null) {
    return (
      <div className="flex flex-col items-center gap-4 py-6 text-center">
        <span className="relative grid size-28 place-items-center text-(--area)">
          {/* The pulsing ring is drawn over the button, so it must let presses through. */}
          <span
            aria-hidden="true"
            className="sm-ring pointer-events-none absolute inset-0 rounded-full border-[3px] border-current"
          />
          <Button
            variant="primary"
            aria-label={t`Stop recording`}
            className="size-28 rounded-full bg-none! bg-(--area)! border-(--area)!"
            onPress={() => void stop()}
          >
            <Square aria-hidden="true" className="size-9 fill-current" />
          </Button>
        </span>
        <p role="status" className="flex flex-col gap-1">
          <span className="font-semibold">
            <Trans>Recording</Trans> <span className="font-mono">{clock(elapsed)}</span>
          </span>
          <span className="text-text-2">
            <Trans>Press the button again when you're done.</Trans>
          </span>
        </p>
      </div>
    );
  }

  return (
    <div className="grid gap-6 desktop:grid-cols-[auto_1fr] desktop:items-center">
      <div className="flex flex-col items-center gap-3 text-center">
        <Button
          variant="primary"
          aria-label={t`Start recording`}
          isDisabled={!canRecord()}
          isPending={asking}
          className="size-28 rounded-full bg-none! bg-(--area)! border-(--area)!"
          onPress={() => void record()}
        >
          <Mic aria-hidden="true" className="size-10" />
        </Button>
        <span className="font-semibold">
          <Trans>Press to record</Trans>
        </span>
        <span className="max-w-56 text-sm text-text-2">
          {canRecord() ? (
            <Trans>Your browser will ask to use the microphone the first time.</Trans>
          ) : (
            <Trans>Recording needs the page to be opened on this computer, or over HTTPS.</Trans>
          )}
        </span>
      </div>
      <div className="flex flex-col gap-4">
        <DropZone
          aria-label={t`Drop a recording here`}
          getDropOperation={() => 'copy'}
          onDrop={(event) => {
            const item = event.items.find((entry) => entry.kind === 'file');
            if (item?.kind === 'file') {
              void item.getFile().then(takeFile);
            }
          }}
          className="flex flex-col items-center gap-3 rounded-panel border-[1.5px] border-dashed border-dash px-6 py-8 text-center data-[drop-target]:border-solid data-[drop-target]:border-(--area) data-[drop-target]:bg-(--area-soft)"
        >
          <Upload aria-hidden="true" className="size-7 text-text-2" />
          <span className="font-semibold">
            <Trans>Drop a recording here</Trans>
          </span>
          <FileTrigger
            acceptedFileTypes={ACCEPTED}
            onSelect={(files) => {
              const file = files?.[0];
              if (file) void takeFile(file);
            }}
          >
            <Button>
              <FileAudio aria-hidden="true" className="size-4" />
              <Trans>Choose a file</Trans>
            </Button>
          </FileTrigger>
          <span className="text-sm text-text-2">
            <Trans>WAV, MP3, M4A, FLAC, OGG or WEBM, up to 25 MB.</Trans>
          </span>
        </DropZone>
        <Select
          label={t`Or use a sample clip`}
          placeholder={t`Pick a sample`}
          value={null}
          onChange={(id) => void takeSample(id)}
          options={SAMPLE_CLIPS.map((clip) => ({ id: clip.id, label: i18n._(clip.label) }))}
        />
      </div>
      {problem !== null ? (
        <div className="desktop:col-span-2">
          <RecorderNotice problem={problem} />
        </div>
      ) : null}
    </div>
  );
}

function RecorderNotice({ problem }: { problem: RecorderProblem | 'too-big' | 'sample' }) {
  switch (problem) {
    case 'refused':
      return (
        <Notice tone="warn" title={<Trans>The browser did not allow the microphone</Trans>}>
          <Trans>
            Allow it from the icon next to the address, then press record again. You can also choose
            a file instead.
          </Trans>
        </Notice>
      );
    case 'no-microphone':
      return (
        <Notice tone="warn" title={<Trans>No microphone was found</Trans>}>
          <Trans>Connect one and press record again, or choose a file instead.</Trans>
        </Notice>
      );
    case 'unsupported':
      return (
        <Notice tone="warn" title={<Trans>This browser cannot record here</Trans>}>
          <Trans>
            Choose a file instead, or open the page on the computer that runs the gateway.
          </Trans>
        </Notice>
      );
    case 'too-big':
      return (
        <Notice tone="warn" title={<Trans>That file is too big</Trans>}>
          <Trans>Choose a file of 25 MB or less.</Trans>
        </Notice>
      );
    case 'sample':
      return (
        <Notice tone="bad" title={<Trans>The sample clip could not be loaded</Trans>}>
          <Trans>Try again, or choose a file instead.</Trans>
        </Notice>
      );
    default:
      return (
        <Notice tone="bad" title={<Trans>Recording did not start</Trans>}>
          <Trans>Try again, or choose a file instead.</Trans>
        </Notice>
      );
  }
}

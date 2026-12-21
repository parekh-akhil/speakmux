/**
 * Saving settings from the page. A save sends the version of the settings
 * file the page read; the gateway checks the result as it does at start and
 * applies it at once, or writes nothing. What happened shows in
 * `SettingsOutcome`: saved with Undo, refused because the file was changed
 * by hand (with Reload from file), or refused with the problems it would
 * have had.
 */
import { Trans } from '@lingui/react/macro';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import {
  type Applied,
  type Change,
  configQuery,
  reloadSettings,
  saveChanges,
  undoSettings,
  useSignedIn,
} from '../../api/admin';
import { GatewayError } from '../../api/gateway';
import { Button } from '../../ui/Button';
import { Notice } from '../../ui/Notice';

/** What the last save, undo or reload came to. */
export type Outcome =
  | { kind: 'saved'; applied: Applied }
  | { kind: 'undone'; applied: Applied }
  | { kind: 'reloaded'; applied: Applied }
  | { kind: 'conflict' }
  | { kind: 'problems'; problems: string[] }
  | { kind: 'failed'; message: string };

export interface Settings {
  /** Whether the page may change settings: the gateway runs from a file. */
  canChange: boolean;
  /** Whether the page has read the settings yet, so `canChange` is known. */
  read: boolean;
  /** Whether the gateway runs the file as it is on disk. */
  applied: boolean;
  /** Whether a save, undo or reload is under way. */
  busy: boolean;
  outcome: Outcome | null;
  /** Saves `changes`; whether they were saved. */
  save: (changes: Change[]) => Promise<boolean>;
  undo: () => Promise<void>;
  reload: () => Promise<void>;
  dismiss: () => void;
}

export function useSettings(): Settings {
  const signedIn = useSignedIn();
  const config = useQuery({ ...configQuery, enabled: signedIn });
  const client = useQueryClient();
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<Outcome | null>(null);

  /**
   * The version of the settings the gateway runs, which the page shows. A
   * file changed by hand since has another version, so a save is refused
   * until it is reloaded, and the hand edit is never mixed in unseen.
   */
  const version = async () =>
    (await client.fetchQuery({ ...configQuery, staleTime: 0 })).running_version;

  const run = async (
    call: () => Promise<Applied>,
    kind: 'saved' | 'undone' | 'reloaded',
  ): Promise<boolean> => {
    setBusy(true);
    try {
      const applied = await call();
      setOutcome({ kind, applied });
      return true;
    } catch (error) {
      setOutcome(failure(error));
      return false;
    } finally {
      await client.invalidateQueries({ queryKey: ['admin'] });
      setBusy(false);
    }
  };

  return {
    canChange: config.data?.can_change === true,
    read: config.data !== undefined,
    applied: config.data?.applied !== false,
    busy,
    outcome,
    save: async (changes) => run(async () => saveChanges(await version(), changes), 'saved'),
    undo: async () => {
      await run(async () => undoSettings(await version()), 'undone');
    },
    reload: async () => {
      await run(reloadSettings, 'reloaded');
    },
    dismiss: () => setOutcome(null),
  };
}

/** What a refused save, undo or reload came to. */
function failure(error: unknown): Outcome {
  if (error instanceof GatewayError) {
    if (error.code === 'config_changed') return { kind: 'conflict' };
    if (error.code === 'config_has_problems') {
      return { kind: 'problems', problems: error.problems };
    }
    return { kind: 'failed', message: error.message };
  }
  return { kind: 'failed', message: String(error) };
}

/**
 * What the last save came to, with Undo after a save, and a note when the
 * file was changed by hand and is not in use yet.
 */
export function SettingsOutcome({ settings }: { settings: Settings }) {
  const { outcome } = settings;
  const reload = (
    <Button isDisabled={settings.busy} onPress={() => void settings.reload()}>
      <Trans>Reload from file</Trans>
    </Button>
  );
  return (
    <div className="flex flex-col gap-3 empty:hidden" aria-live="polite">
      {!settings.applied && outcome?.kind !== 'conflict' ? (
        <Notice
          tone="info"
          title={<Trans>The settings file was changed by hand</Trans>}
          action={reload}
        >
          <Trans>The gateway still runs the settings from before. Reload to use the file.</Trans>
        </Notice>
      ) : null}
      {outcome ? <Shown outcome={outcome} settings={settings} reload={reload} /> : null}
    </div>
  );
}

/** Why the last save was refused, inside a dialog that stays open. */
export function Refused({ settings }: { settings: Settings }) {
  const { outcome } = settings;
  if (outcome === null || outcome.kind === 'saved' || outcome.kind === 'undone') return null;
  if (outcome.kind === 'reloaded') return null;
  const reload = (
    <Button isDisabled={settings.busy} onPress={() => void settings.reload()}>
      <Trans>Reload from file</Trans>
    </Button>
  );
  return <Shown outcome={outcome} settings={settings} reload={reload} />;
}

function Shown({
  outcome,
  settings,
  reload,
}: {
  outcome: Outcome;
  settings: Settings;
  reload: React.ReactNode;
}) {
  switch (outcome.kind) {
    case 'saved':
    case 'undone':
    case 'reloaded': {
      const undo =
        outcome.applied.backups > 0 ? (
          <Button isDisabled={settings.busy} onPress={() => void settings.undo()}>
            <Trans>Undo</Trans>
          </Button>
        ) : null;
      return (
        <Notice tone="ok" title={<Title kind={outcome.kind} />} action={undo}>
          {outcome.applied.restart_needed.length > 0 ? (
            <Trans>
              Restart the gateway for these to take effect:{' '}
              {outcome.applied.restart_needed.join(', ')}.
            </Trans>
          ) : (
            <Trans>The next request uses it.</Trans>
          )}
        </Notice>
      );
    }
    case 'conflict':
      return (
        <Notice tone="warn" title={<Trans>Nothing was saved</Trans>} action={reload}>
          <Trans>
            The settings file was changed by hand after this page read it. Reload it, then make the
            change again.
          </Trans>
        </Notice>
      );
    case 'problems':
      return (
        <Notice tone="bad" title={<Trans>Nothing was changed</Trans>}>
          <p>
            <Trans>The settings would have these problems:</Trans>
          </p>
          <ul className="m-0 mt-1 flex list-disc flex-col gap-1 ps-5 text-sm">
            {outcome.problems.map((problem, index) => (
              <li key={index}>{problem}</li>
            ))}
          </ul>
        </Notice>
      );
    case 'failed':
      return (
        <Notice tone="bad" title={<Trans>Nothing was changed</Trans>}>
          {outcome.message}
        </Notice>
      );
  }
}

function Title({ kind }: { kind: 'saved' | 'undone' | 'reloaded' }) {
  switch (kind) {
    case 'saved':
      return <Trans>Saved and in use</Trans>;
    case 'undone':
      return <Trans>Back to the settings before</Trans>;
    case 'reloaded':
      return <Trans>Reloaded from the file</Trans>;
  }
}

/** The microphone of a live transcription: start, how long it has listened, and stop. */
import { useEffect, useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { canRecord, type RecorderProblem } from '../../audio/microphone';
import { clock } from '../../i18n/format';
import { MicButton } from '../shared/MicButton';
import { MicProblem } from '../shared/MicProblem';

export function LiveMicrophone({
  microphone,
  problem,
  isDisabled,
  onStart,
  onStop,
}: {
  microphone: 'off' | 'asking' | 'on';
  problem: RecorderProblem | null;
  isDisabled: boolean;
  onStart: () => void;
  onStop: () => void;
}) {
  const { t } = useLingui();
  return (
    <div className="flex flex-col items-center gap-4 py-4 text-center">
      {microphone === 'on' ? (
        <>
          <MicButton isOn label={t`Stop listening`} onPress={onStop} />
          <p role="status" className="flex flex-col gap-1">
            <span className="font-semibold">
              <Trans>Listening</Trans> <Elapsed />
            </span>
            <span className="text-text-2">
              <Trans>Speak, and the words appear below. Press the button when you're done.</Trans>
            </span>
          </p>
        </>
      ) : (
        <>
          <MicButton
            isOn={false}
            label={t`Start listening`}
            isDisabled={isDisabled || !canRecord()}
            isPending={microphone === 'asking'}
            onPress={onStart}
          />
          <p className="flex max-w-md flex-col gap-1">
            <span className="font-semibold">
              <Trans>Press and speak</Trans>
            </span>
            <span className="text-sm text-text-2">
              {canRecord() ? (
                <Trans>
                  What the microphone hears goes to the service while you speak, until you stop.
                </Trans>
              ) : (
                <Trans>
                  The microphone needs the page to be opened on this computer, or over HTTPS.
                </Trans>
              )}
            </span>
          </p>
        </>
      )}
      {problem !== null ? <MicProblem problem={problem} /> : null}
    </div>
  );
}

/** How long it has been on the page. */
function Elapsed() {
  const [elapsed, setElapsed] = useState(0);
  useEffect(() => {
    const started = Date.now();
    const timer = window.setInterval(() => setElapsed((Date.now() - started) / 1000), 250);
    return () => window.clearInterval(timer);
  }, []);
  return (
    <span aria-hidden="true" className="font-mono">
      {clock(elapsed)}
    </span>
  );
}

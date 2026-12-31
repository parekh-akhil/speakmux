/** Why the microphone did not open, and what to do about it. */
import { Trans } from '@lingui/react/macro';
import type { RecorderProblem } from '../../audio/microphone';
import { Notice } from '../../ui/Notice';

export function MicProblem({ problem }: { problem: RecorderProblem }) {
  switch (problem) {
    case 'refused':
      return (
        <Notice tone="warn" title={<Trans>The browser did not allow the microphone</Trans>}>
          <Trans>Allow it from the icon next to the address, then press the button again.</Trans>
        </Notice>
      );
    case 'no-microphone':
      return (
        <Notice tone="warn" title={<Trans>No microphone was found</Trans>}>
          <Trans>Connect one and press the button again.</Trans>
        </Notice>
      );
    default:
      return (
        <Notice tone="bad" title={<Trans>The microphone did not start</Trans>}>
          <Trans>Press the button to try again.</Trans>
        </Notice>
      );
  }
}

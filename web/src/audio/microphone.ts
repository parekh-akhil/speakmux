/**
 * The microphone, as mono samples while someone speaks. An audio worklet
 * collects them. Recording a clip and live transcription both use it.
 */

/** Why the microphone could not be opened. */
export type RecorderProblem = 'unsupported' | 'refused' | 'no-microphone' | 'failed';

/** An open microphone. */
export interface Microphone {
  /** The samples in one second. */
  rate: number;
  /** Closes it; no samples come after. */
  close: () => Promise<void>;
}

/** Whether this browser can record here (it needs a secure page and an audio worklet). */
export function canRecord(): boolean {
  return (
    typeof window !== 'undefined' &&
    window.isSecureContext &&
    typeof navigator.mediaDevices?.getUserMedia === 'function' &&
    typeof AudioWorkletNode !== 'undefined'
  );
}

/** Reads the problem out of an error from getUserMedia. */
function problemOf(error: unknown): RecorderProblem {
  if (error instanceof DOMException) {
    if (error.name === 'NotAllowedError' || error.name === 'SecurityError') return 'refused';
    if (error.name === 'NotFoundError' || error.name === 'OverconstrainedError') {
      return 'no-microphone';
    }
  }
  return 'failed';
}

/**
 * Opens the microphone and gives `onSamples` what it hears, from -1 to 1.
 * Rejects with an error whose message is a RecorderProblem.
 */
export async function openMicrophone(
  onSamples: (samples: Float32Array) => void,
): Promise<Microphone> {
  if (!canRecord()) {
    throw new Error('unsupported' satisfies RecorderProblem);
  }
  let stream: MediaStream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({
      audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true },
    });
  } catch (error) {
    throw new Error(problemOf(error), { cause: error });
  }
  const context = new AudioContext();
  const release = async () => {
    for (const track of stream.getTracks()) track.stop();
    await context.close();
  };
  try {
    await context.audioWorklet.addModule('/recorder-worklet.js');
    const source = context.createMediaStreamSource(stream);
    const node = new AudioWorkletNode(context, 'speakmux-recorder');
    const silent = context.createGain();
    silent.gain.value = 0;
    node.port.onmessage = (event: MessageEvent<Float32Array>) => onSamples(event.data);
    source.connect(node).connect(silent).connect(context.destination);
    return {
      rate: context.sampleRate,
      close: async () => {
        source.disconnect();
        node.port.onmessage = null;
        await release();
      },
    };
  } catch (error) {
    await release();
    throw new Error('failed' satisfies RecorderProblem, { cause: error });
  }
}

/**
 * Recording from the microphone into a 16 kHz mono WAV file, as design
 * section 5.7 asks, so the gateway needs no decoder. An audio worklet
 * collects the samples; an OfflineAudioContext resamples them; wav.ts writes
 * the file. Nothing leaves the browser until the page sends the file.
 */
import { encodeWav } from './wav';

/** The rate of a recorded clip. */
export const RECORDING_RATE = 16_000;

/** The longest recording; it stops by itself then. */
export const MAX_RECORDING_SECONDS = 300;

/** Why recording could not start. */
export type RecorderProblem = 'unsupported' | 'refused' | 'no-microphone' | 'failed';

/** A recording in progress. */
export interface Recording {
  /** Stops and gives the WAV file. */
  stop: () => Promise<Blob>;
  /** Stops and throws the audio away. */
  cancel: () => void;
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
export function problemOf(error: unknown): RecorderProblem {
  if (error instanceof DOMException) {
    if (error.name === 'NotAllowedError' || error.name === 'SecurityError') return 'refused';
    if (error.name === 'NotFoundError' || error.name === 'OverconstrainedError') {
      return 'no-microphone';
    }
  }
  return 'failed';
}

/** Starts recording. Rejects with a RecorderProblem string. */
export async function startRecording(onLimit: () => void): Promise<Recording> {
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
  await context.audioWorklet.addModule('/recorder-worklet.js');
  const source = context.createMediaStreamSource(stream);
  const node = new AudioWorkletNode(context, 'speakmux-recorder');
  const silent = context.createGain();
  silent.gain.value = 0;
  const chunks: Float32Array[] = [];
  node.port.onmessage = (event: MessageEvent<Float32Array>) => chunks.push(event.data);
  source.connect(node).connect(silent).connect(context.destination);
  const limit = window.setTimeout(onLimit, MAX_RECORDING_SECONDS * 1000);

  const finish = async () => {
    window.clearTimeout(limit);
    source.disconnect();
    node.port.onmessage = null;
    for (const track of stream.getTracks()) track.stop();
    const rate = context.sampleRate;
    await context.close();
    return rate;
  };

  return {
    stop: async () => {
      const rate = await finish();
      const samples = concat(chunks);
      const resampled = await resample(samples, rate, RECORDING_RATE);
      return new Blob([encodeWav(resampled, RECORDING_RATE)], { type: 'audio/wav' });
    },
    cancel: () => void finish(),
  };
}

function concat(chunks: Float32Array[]): Float32Array<ArrayBuffer> {
  const length = chunks.reduce((sum, chunk) => sum + chunk.length, 0);
  const all = new Float32Array(length);
  let offset = 0;
  for (const chunk of chunks) {
    all.set(chunk, offset);
    offset += chunk.length;
  }
  return all;
}

async function resample(
  samples: Float32Array<ArrayBuffer>,
  from: number,
  to: number,
): Promise<Float32Array> {
  if (from === to || samples.length === 0) return samples;
  const frames = Math.max(1, Math.ceil((samples.length * to) / from));
  const offline = new OfflineAudioContext(1, frames, to);
  const buffer = offline.createBuffer(1, samples.length, from);
  buffer.copyToChannel(samples, 0);
  const source = offline.createBufferSource();
  source.buffer = buffer;
  source.connect(offline.destination);
  source.start();
  const rendered = await offline.startRendering();
  return rendered.getChannelData(0);
}

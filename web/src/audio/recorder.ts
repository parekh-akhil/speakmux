/**
 * Recording from the microphone into a 16 kHz mono WAV file, as design
 * section 5.7 asks, so the gateway needs no decoder. microphone.ts
 * gives the samples; an OfflineAudioContext resamples them; wav.ts writes
 * the file. Nothing leaves the browser until the page sends the file.
 */
import { openMicrophone } from './microphone';
import { encodeWav } from './wav';

/** The rate of a recorded clip. */
const RECORDING_RATE = 16_000;

/** The longest recording; it stops by itself then. */
const MAX_RECORDING_SECONDS = 300;

/** A recording in progress. */
export interface Recording {
  /** Stops and gives the WAV file. */
  stop: () => Promise<Blob>;
  /** Stops and throws the audio away. */
  cancel: () => void;
}

/** Starts recording. Rejects with an error whose message is a RecorderProblem. */
export async function startRecording(onLimit: () => void): Promise<Recording> {
  const chunks: Float32Array[] = [];
  const microphone = await openMicrophone((samples) => chunks.push(samples));
  const limit = window.setTimeout(onLimit, MAX_RECORDING_SECONDS * 1000);

  const finish = async () => {
    window.clearTimeout(limit);
    await microphone.close();
  };

  return {
    stop: async () => {
      await finish();
      const samples = concat(chunks);
      const resampled = await resample(samples, microphone.rate, RECORDING_RATE);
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

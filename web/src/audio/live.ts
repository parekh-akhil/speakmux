/**
 * Plays a WAV file while it arrives. Each part becomes one buffer of Web
 * Audio, set to start when the one before it ends, so the parts sound as one
 * clip. When the parts come too slowly there is a pause, and the sound goes
 * on with the next one.
 */
import { wavFormat, type WavFormat } from './wav';

/** A clip that plays while it arrives. */
export interface LiveSound {
  /** Plays the next part of the file; the first starts with its header. */
  push: (part: Uint8Array) => void;
  /** Says that no part follows. Resolves when the last has been heard or the sound is stopped. */
  finish: () => Promise<void>;
  /** Silences it for good. */
  stop: () => void;
}

/**
 * The rate the sound is played at: the one of every service today. Parts at
 * the same rate join without a click; the browser converts any other.
 */
const RATE = 24_000;

/** How far ahead a sound is set, in seconds, so that the next part has time to come. */
const LEAD = 0.15;

/** How long the sound may take to start before it counts as held back, in milliseconds. */
const PATIENCE = 1_000;

/** Whether this browser can play sound while it arrives. */
export function canPlayLive(): boolean {
  return typeof AudioContext !== 'undefined';
}

/**
 * Gets ready to play. Call it from the press that asks for the speech: a
 * browser lets a page make sound only after one.
 */
export function startLiveSound(): LiveSound {
  const context = new AudioContext({ sampleRate: RATE });
  const ready = context.resume();
  let format: WavFormat | null | undefined;
  /** The bytes of a header or a frame that is not complete. */
  let cut: Uint8Array = new Uint8Array(0);
  /** When the next part starts, on the clock of the context. */
  let next = 0;
  let last: AudioBufferSourceNode | null = null;
  let over = false;
  let heard: () => void = () => undefined;
  const ended = new Promise<void>((resolve) => {
    heard = resolve;
  });

  const stop = () => {
    if (over) return;
    over = true;
    heard();
    void context.close();
  };

  const push = (part: Uint8Array) => {
    if (over || format === null) return;
    let bytes = joined(cut, part);
    if (format === undefined) {
      const found = wavFormat(bytes);
      cut = bytes;
      if (found === 'more') return;
      format = found?.bits === 16 ? found : null;
      if (format === null) return;
      bytes = bytes.slice(format.dataStart);
    }
    const { channels, sampleRate, frameBytes } = format;
    const frames = Math.floor(bytes.length / frameBytes);
    cut = bytes.slice(frames * frameBytes);
    if (frames === 0) return;
    const view = new DataView(bytes.buffer);
    const buffer = context.createBuffer(channels, frames, sampleRate);
    for (let channel = 0; channel < channels; channel += 1) {
      const samples = buffer.getChannelData(channel);
      for (let frame = 0; frame < frames; frame += 1) {
        samples[frame] = view.getInt16(frame * frameBytes + channel * 2, true) / 0x8000;
      }
    }
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(context.destination);
    if (next <= context.currentTime) next = context.currentTime + LEAD;
    source.start(next);
    next += frames / sampleRate;
    last = source;
  };

  const finish = async () => {
    await Promise.race([ready, new Promise((resolve) => setTimeout(resolve, PATIENCE))]);
    // A sound that the browser holds back, or that is over, has no end to wait for.
    if (last === null || context.state !== 'running' || next <= context.currentTime) stop();
    else last.onended = stop;
    await ended;
  };

  return { push, finish, stop };
}

function joined(first: Uint8Array, second: Uint8Array): Uint8Array {
  const all = new Uint8Array(first.length + second.length);
  all.set(first);
  all.set(second, first.length);
  return all;
}

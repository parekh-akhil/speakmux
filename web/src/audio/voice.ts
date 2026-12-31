/**
 * Plays what a voice agent says while it arrives: mono 16-bit samples, one
 * answer after another. When someone speaks over it, it falls silent at once
 * and says how much of the answer was heard.
 */

/** The rate the gateway's agents speak at, in samples a second. */
const VOICE_RATE = 24_000;

/** How far ahead a sound is set, in seconds, so that the next part has time to come. */
const LEAD = 0.1;

/** How much of an answer was heard before it was cut off. */
export interface Cut {
  item: string;
  /** The milliseconds of it that were heard. */
  ms: number;
}

/** The voice of an agent. */
export interface AgentVoice {
  /** Plays the next samples of the answer `item`. */
  push: (item: string, samples: Uint8Array) => void;
  /** Falls silent; tells what it cut off, or null when nothing was left to play. */
  hush: () => Cut | null;
  /** Silences it for good. */
  stop: () => void;
}

/** One part of an answer that is set to play. */
interface Part {
  source: AudioBufferSourceNode;
  item: string;
  start: number;
  length: number;
}

/**
 * Gets ready to speak. Call it from the press that starts the conversation:
 * a browser lets a page make sound only after one. `onQuiet` hears of each
 * time everything so far has been played.
 */
export function startVoice(onQuiet: () => void): AgentVoice {
  const context = new AudioContext({ sampleRate: VOICE_RATE });
  void context.resume();
  let parts: Part[] = [];
  /** The answer the parts belong to, and what was heard of it in parts that are over. */
  let item: string | null = null;
  let heard = 0;
  /** An answer that was cut off: the rest of it is not played. */
  let cut: string | null = null;
  let next = 0;
  let over = false;

  const ended = (part: Part) => {
    if (!parts.includes(part)) return;
    parts = parts.filter((other) => other !== part);
    if (part.item === item) heard += part.length;
    if (parts.length === 0) onQuiet();
  };

  const push = (of: string, samples: Uint8Array) => {
    const frames = Math.floor(samples.length / 2);
    if (over || of === cut || frames === 0) return;
    if (of !== item) {
      item = of;
      heard = 0;
    }
    const view = new DataView(samples.buffer, samples.byteOffset, samples.byteLength);
    const buffer = context.createBuffer(1, frames, VOICE_RATE);
    const channel = buffer.getChannelData(0);
    for (let frame = 0; frame < frames; frame += 1) {
      channel[frame] = view.getInt16(frame * 2, true) / 0x8000;
    }
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(context.destination);
    if (next <= context.currentTime) next = context.currentTime + LEAD;
    const part = { source, item: of, start: next, length: frames / VOICE_RATE };
    source.onended = () => ended(part);
    source.start(next);
    next += part.length;
    parts.push(part);
  };

  const hush = (): Cut | null => {
    const left = parts;
    parts = [];
    next = 0;
    for (const { source } of left) {
      source.onended = null;
      source.stop();
    }
    if (item === null || left.length === 0) return null;
    const now = context.currentTime;
    const playing = left
      .filter((part) => part.item === item)
      .reduce((sum, { start, length }) => sum + Math.min(length, Math.max(0, now - start)), 0);
    const found = { item, ms: Math.floor((heard + playing) * 1_000) };
    cut = item;
    return found;
  };

  const stop = () => {
    if (over) return;
    over = true;
    hush();
    void context.close();
  };

  return { push, hush, stop };
}

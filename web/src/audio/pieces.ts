/**
 * The microphone's samples as pieces of mono 16-bit audio at 16 kHz, ready
 * for a live transcription. The rate is brought down while the audio comes,
 * with a low-pass filter (a windowed sinc), so that no high tone folds back
 * into the speech.
 */

/** The rate of the pieces, in samples a second. */
export const PIECE_RATE = 16_000;

/** The samples of one piece: 100 milliseconds. */
const PIECE = PIECE_RATE / 10;

/** How many zero crossings of the filter are kept on each side. */
const CROSSINGS = 12;

/** The part of the lower rate's range that is kept. */
const KEPT = 0.92;

/** What cuts samples into pieces. */
export interface Pieces {
  /** Takes the next samples, from -1 to 1. */
  push: (samples: Float32Array) => void;
  /** Gives the last piece, which may be shorter. */
  end: () => void;
}

/** Cuts samples of `rate` a second into pieces for `onPiece`. */
export function pieces(rate: number, onPiece: (piece: Int16Array) => void): Pieces {
  const lower = resampler(rate);
  let piece = new Int16Array(PIECE);
  let filled = 0;
  const take = (samples: Float32Array) => {
    for (const sample of lower(samples)) {
      const clamped = Math.max(-1, Math.min(1, sample));
      piece[filled] = clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff;
      filled += 1;
      if (filled === PIECE) {
        onPiece(piece);
        piece = new Int16Array(PIECE);
        filled = 0;
      }
    }
  };
  return {
    push: take,
    end: () => {
      // What the filter still holds back.
      take(new Float32Array(Math.ceil(rate / 100)));
      if (filled > 0) onPiece(piece.slice(0, filled));
      filled = 0;
    },
  };
}

function divisor(a: number, b: number): number {
  return b === 0 ? a : divisor(b, a % b);
}

/** Brings samples of `rate` a second to PIECE_RATE, a stretch at a time. */
function resampler(rate: number): (samples: Float32Array) => Float32Array {
  if (rate === PIECE_RATE) return (samples) => samples;
  const from = Math.round(rate);
  const common = divisor(from, PIECE_RATE);
  /** Each sample out is `step` / `phases` samples in after the one before. */
  const step = from / common;
  const phases = PIECE_RATE / common;
  const cutoff = Math.min(1, PIECE_RATE / from) * KEPT;
  const half = Math.ceil(CROSSINGS / cutoff);
  const filters: Float32Array[] = [];
  /** The samples the next ones out are made of, the oldest first. */
  let held = new Float32Array(half - 1);
  /** Where the next one out is in `held`: a sample, and a part of the way to the next. */
  let at = half - 1;
  let phase = 0;
  return (samples) => {
    const all = new Float32Array(held.length + samples.length);
    all.set(held);
    all.set(samples, held.length);
    const out: number[] = [];
    while (at + half < all.length) {
      const filter = (filters[phase] ??= filterAt(phase / phases, half, cutoff));
      let sum = 0;
      for (let index = 0; index < filter.length; index += 1) {
        sum += (filter[index] ?? 0) * (all[at - half + 1 + index] ?? 0);
      }
      out.push(sum);
      phase += step;
      at += Math.floor(phase / phases);
      phase %= phases;
    }
    const done = Math.min(at - half + 1, all.length);
    held = all.slice(done);
    at -= done;
    return Float32Array.from(out);
  };
}

/** The filter for a sample that lies `part` of the way between two. */
function filterAt(part: number, half: number, cutoff: number): Float32Array {
  const filter = Float32Array.from({ length: 2 * half }, (_, index) => {
    const away = index - half + 1 - part;
    const turn = Math.PI * cutoff * away;
    const sinc = turn === 0 ? 1 : Math.sin(turn) / turn;
    const fade = Math.abs(away) >= half ? 0 : 0.5 + 0.5 * Math.cos((Math.PI * away) / half);
    return sinc * fade;
  });
  const sum = filter.reduce((total, value) => total + value, 0);
  return filter.map((value) => value / sum);
}

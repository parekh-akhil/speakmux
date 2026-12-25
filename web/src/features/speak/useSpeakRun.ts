/**
 * Runs one speech request per choice, side by side, and keeps each one's
 * state. A new run cancels the one before it. A single request can be played
 * as it arrives.
 */
import { useCallback, useEffect, useRef, useState } from 'react';
import { speak, type SpeechRequest, type SpeechResult } from '../../api/gateway';
import type { Routing } from '../../api/routing';
import { isStreamingOff, speakAsItArrives } from '../../api/speechStream';
import { startLiveSound } from '../../audio/live';
import { wavDuration, wholeWav } from '../../audio/wav';

/** When the sound of a result that was played as it arrived came, in milliseconds. */
export interface Timing {
  first: number;
  total: number;
}

export type RunState =
  | { status: 'pending' }
  /** It plays while it arrives; `silence` stops the sound, not the answer. */
  | { status: 'arriving'; routing: Routing; silence: () => void }
  | { status: 'done'; result: SpeechResult; duration: number | null; timing: Timing | null }
  | { status: 'error'; error: unknown };

export interface Run {
  id: number;
  requests: SpeechRequest[];
  states: RunState[];
}

async function durationOf(
  result: SpeechResult,
  format: string | undefined,
): Promise<number | null> {
  if (format !== undefined && format !== 'wav') return null;
  return wavDuration(await result.audio.arrayBuffer());
}

/** Speaks `request` and gives the whole answer. */
async function whole(request: SpeechRequest, signal: AbortSignal): Promise<RunState> {
  const result = await speak(request, signal);
  return {
    status: 'done',
    result,
    duration: await durationOf(result, request.format),
    timing: null,
  };
}

/**
 * Speaks `request`, plays it while it arrives, and gives the whole answer
 * once it has been heard. A gateway that streams nothing gives it whole.
 */
async function live(
  request: SpeechRequest,
  signal: AbortSignal,
  show: (state: RunState) => void,
): Promise<RunState> {
  const sound = startLiveSound();
  signal.addEventListener('abort', sound.stop);
  try {
    const { parts, routing, firstMs, totalMs } = await speakAsItArrives(
      request,
      {
        onStart: (routing) => show({ status: 'arriving', routing, silence: sound.stop }),
        onAudio: sound.push,
      },
      signal,
    );
    await sound.finish();
    const result = { audio: wholeWav(parts), routing };
    return {
      status: 'done',
      result,
      duration: await durationOf(result, 'wav'),
      timing: { first: firstMs, total: totalMs },
    };
  } catch (error) {
    sound.stop();
    if (isStreamingOff(error)) return whole(request, signal);
    throw error;
  }
}

export function useSpeakRun() {
  const [run, setRun] = useState<Run | null>(null);
  const controller = useRef<AbortController | null>(null);
  const counter = useRef(0);

  useEffect(() => () => controller.current?.abort(), []);

  const start = useCallback((requests: SpeechRequest[], asItArrives: boolean) => {
    controller.current?.abort();
    const abort = new AbortController();
    controller.current = abort;
    const id = ++counter.current;
    setRun({ id, requests, states: requests.map(() => ({ status: 'pending' })) });
    requests.forEach((request, index) => {
      const show = (state: RunState) => {
        if (abort.signal.aborted) return;
        setRun((current) =>
          current?.id === id
            ? {
                ...current,
                states: current.states.map((old, at) => (at === index ? state : old)),
              }
            : current,
        );
      };
      void (asItArrives ? live(request, abort.signal, show) : whole(request, abort.signal))
        .catch((error: unknown) => ({ status: 'error' as const, error }))
        .then(show);
    });
  }, []);

  return { run, start };
}

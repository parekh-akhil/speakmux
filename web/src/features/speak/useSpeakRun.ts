/**
 * Runs one speech request per choice, side by side, and keeps each one's
 * state. A new run cancels the one before it.
 */
import { useCallback, useEffect, useRef, useState } from 'react';
import { speak, type SpeechRequest, type SpeechResult } from '../../api/gateway';
import { wavDuration } from '../../audio/wav';

export type RunState =
  | { status: 'pending' }
  | { status: 'done'; result: SpeechResult; duration: number | null }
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

export function useSpeakRun(key: string | null) {
  const [run, setRun] = useState<Run | null>(null);
  const controller = useRef<AbortController | null>(null);
  const counter = useRef(0);

  useEffect(() => () => controller.current?.abort(), []);

  const start = useCallback(
    (requests: SpeechRequest[]) => {
      controller.current?.abort();
      const abort = new AbortController();
      controller.current = abort;
      const id = ++counter.current;
      setRun({ id, requests, states: requests.map(() => ({ status: 'pending' })) });
      requests.forEach((request, index) => {
        void speak(request, key, abort.signal)
          .then(async (result) => ({
            status: 'done' as const,
            result,
            duration: await durationOf(result, request.format),
          }))
          .catch((error: unknown) => ({ status: 'error' as const, error }))
          .then((state) => {
            if (abort.signal.aborted) return;
            setRun((current) =>
              current?.id === id
                ? {
                    ...current,
                    states: current.states.map((old, at) => (at === index ? state : old)),
                  }
                : current,
            );
          });
      });
    },
    [key],
  );

  return { run, start };
}

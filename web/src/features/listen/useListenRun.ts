/** Runs one transcription per choice, side by side; a new run cancels the last. */
import { useCallback, useEffect, useRef, useState } from 'react';
import { transcribe, type TranscriptionRequest, type TranscriptResult } from '../../api/gateway';

export type ListenState =
  | { status: 'pending' }
  | { status: 'done'; result: TranscriptResult }
  | { status: 'error'; error: unknown };

export interface ListenRun {
  id: number;
  requests: TranscriptionRequest[];
  states: ListenState[];
}

export function useListenRun(key: string | null) {
  const [run, setRun] = useState<ListenRun | null>(null);
  const controller = useRef<AbortController | null>(null);
  const counter = useRef(0);

  useEffect(() => () => controller.current?.abort(), []);

  const start = useCallback(
    (requests: TranscriptionRequest[]) => {
      controller.current?.abort();
      const abort = new AbortController();
      controller.current = abort;
      const id = ++counter.current;
      setRun({ id, requests, states: requests.map(() => ({ status: 'pending' })) });
      requests.forEach((request, index) => {
        void transcribe(request, key, abort.signal)
          .then((result): ListenState => ({ status: 'done', result }))
          .catch((error: unknown): ListenState => ({ status: 'error', error }))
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

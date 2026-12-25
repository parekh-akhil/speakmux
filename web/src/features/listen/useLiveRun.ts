/** Sends what the microphone hears to one live transcription per choice, side by side. */
import { useCallback, useEffect, useRef, useState } from 'react';
import { isOver, openLive, type LiveLine, type LiveRequest, type LiveWords } from '../../api/live';
import { openMicrophone, type Microphone, type RecorderProblem } from '../../audio/microphone';
import { pieces, type Pieces } from '../../audio/pieces';

export interface LiveRun {
  id: number;
  requests: LiveRequest[];
  /** What each of them has heard; null before anything is known. */
  words: (LiveWords | null)[];
}

/** What one run holds open. */
interface Held {
  microphone: Microphone | null;
  cut: Pieces | null;
  lines: LiveLine[];
}

export function useLiveRun() {
  const [run, setRun] = useState<LiveRun | null>(null);
  /** `asking` while the browser asks for the microphone, `on` while it is open. */
  const [microphone, setMicrophone] = useState<'off' | 'asking' | 'on'>('off');
  const [problem, setProblem] = useState<RecorderProblem | null>(null);
  const held = useRef<Held | null>(null);
  const counter = useRef(0);

  /** Closes the microphone and gives the lines that were open. */
  const close = useCallback((): LiveLine[] => {
    const current = held.current;
    held.current = null;
    if (current === null) return [];
    current.cut?.end();
    void current.microphone?.close();
    setMicrophone('off');
    return current.lines;
  }, []);

  const finish = useCallback(() => close().forEach((line) => line.finish()), [close]);

  // Leaving the page ends everything at once.
  useEffect(() => () => close().forEach((line) => line.stop()), [close]);

  const start = useCallback(
    async (requests: LiveRequest[]) => {
      if (held.current !== null) return;
      const mine: Held = { microphone: null, cut: null, lines: [] };
      held.current = mine;
      setProblem(null);
      setMicrophone('asking');
      try {
        const opened = await openMicrophone((samples) => mine.cut?.push(samples));
        if (held.current !== mine) {
          // The page was left while the browser asked.
          void opened.close();
          return;
        }
        mine.microphone = opened;
      } catch (error) {
        if (held.current === mine) held.current = null;
        setMicrophone('off');
        setProblem(error instanceof Error ? (error.message as RecorderProblem) : 'failed');
        return;
      }
      setMicrophone('on');
      const id = ++counter.current;
      const over = new Set<number>();
      setRun({ id, requests, words: requests.map(() => null) });
      mine.lines = requests.map((request, index) =>
        openLive(request, (next) => {
          setRun((current) =>
            current?.id === id
              ? { ...current, words: current.words.map((old, at) => (at === index ? next : old)) }
              : current,
          );
          if (isOver(next)) over.add(index);
          // Nobody listens any more.
          if (over.size === requests.length && held.current === mine) close();
        }),
      );
      mine.cut = pieces(mine.microphone.rate, (piece) => {
        for (const line of mine.lines) line.send(piece);
      });
    },
    [close],
  );

  return { run, microphone, problem, start, finish };
}

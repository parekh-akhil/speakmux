/** Holds one conversation with a voice agent: the microphone, its voice and the line between. */
import { useCallback, useEffect, useRef, useState } from 'react';
import { isDone, openTalk, type Conversation, type TalkLine } from '../../api/talk';
import { openMicrophone, type Microphone, type RecorderProblem } from '../../audio/microphone';
import { pieces, type Pieces } from '../../audio/pieces';
import { startVoice, type AgentVoice } from '../../audio/voice';

/** What one conversation holds open. */
interface Held {
  microphone: Microphone | null;
  cut: Pieces | null;
  line: TalkLine | null;
  voice: AgentVoice;
}

export function useTalk() {
  const [talk, setTalk] = useState<Conversation | null>(null);
  /** `asking` while the browser asks for the microphone, `on` while it is open. */
  const [microphone, setMicrophone] = useState<'off' | 'asking' | 'on'>('off');
  const [problem, setProblem] = useState<RecorderProblem | null>(null);
  const held = useRef<Held | null>(null);

  const stop = useCallback(() => {
    const current = held.current;
    held.current = null;
    if (current === null) return;
    void current.microphone?.close();
    current.line?.stop();
    current.voice.stop();
    setMicrophone('off');
  }, []);

  // Leaving the page ends the conversation.
  useEffect(() => stop, [stop]);

  const start = useCallback(
    async (agent: string) => {
      if (held.current !== null) return;
      const mine: Held = {
        microphone: null,
        cut: null,
        line: null,
        voice: startVoice(() => mine.line?.quiet()),
      };
      held.current = mine;
      setProblem(null);
      setTalk(null);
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
        if (held.current === mine) stop();
        setProblem(error instanceof Error ? (error.message as RecorderProblem) : 'failed');
        return;
      }
      setMicrophone('on');
      mine.line = openTalk(agent, mine.voice, (next) => {
        setTalk(next);
        if (isDone(next) && held.current === mine) stop();
      });
      mine.cut = pieces(mine.microphone.rate, (piece) => mine.line?.send(piece));
    },
    [stop],
  );

  return { talk, microphone, problem, start, stop };
}

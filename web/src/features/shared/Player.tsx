/**
 * Plays one clip: a play and pause button named after what it plays, the
 * waveform, the length and a download. The clip is a Blob held in memory;
 * its object URL is made when the player shows it and released when it goes.
 * A new clip needs a new player (give it a new key).
 */
import { useEffect, useRef, useState } from 'react';
import { useLingui } from '@lingui/react/macro';
import { Download, Pause, Play } from 'lucide-react';
import { clock } from '../../i18n/format';
import { IconButton } from '../../ui/IconButton';
import { Waveform } from '../../ui/Waveform';

export function Player({
  audio,
  name,
  duration,
  fileName,
  area,
}: {
  audio: Blob;
  name: string;
  duration: number | null;
  fileName: string;
  area: 'speak' | 'listen';
}) {
  const { t } = useLingui();
  const [playing, setPlaying] = useState(false);
  const element = useRef<HTMLAudioElement>(null);
  const link = useRef<HTMLAnchorElement>(null);

  useEffect(() => {
    const url = URL.createObjectURL(audio);
    const player = element.current;
    if (player) player.src = url;
    if (link.current) link.current.href = url;
    return () => {
      player?.pause();
      URL.revokeObjectURL(url);
    };
  }, [audio]);

  const toggle = () => {
    const player = element.current;
    if (player === null) return;
    if (player.paused) {
      void player.play().catch(() => setPlaying(false));
    } else {
      player.pause();
    }
  };

  return (
    <div className={`area-${area} flex items-center gap-3`}>
      <IconButton
        tone="primary"
        label={playing ? t`Pause ${name}` : t`Play ${name}`}
        onPress={toggle}
        className="size-14"
      >
        {playing ? (
          <Pause aria-hidden="true" className="size-6" />
        ) : (
          <Play aria-hidden="true" className="ms-0.5 size-6" />
        )}
      </IconButton>
      <Waveform playing={playing} />
      {duration !== null ? (
        <span className="font-mono text-sm text-text-2">{clock(duration)}</span>
      ) : null}
      <a
        ref={link}
        download={fileName}
        aria-label={t`Download ${name}`}
        className="inline-grid size-11 shrink-0 place-items-center rounded-full border border-border bg-panel text-text hover:bg-hover hover:text-text"
      >
        <Download aria-hidden="true" className="size-5" />
      </a>
      <audio
        ref={element}
        preload="metadata"
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onEnded={() => setPlaying(false)}
      />
    </div>
  );
}

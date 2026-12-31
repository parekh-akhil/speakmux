/** Web Audio for the tests, which have none: it keeps what it was asked to play. */

class FakeSource {
  buffer: { data: Float32Array } | null = null;
  startedAt: number | null = null;
  isStopped = false;
  onended: (() => void) | null = null;
  connect() {}
  stop() {
    this.isStopped = true;
  }
  start(at: number) {
    this.startedAt = at;
  }
}

/** Stands in for `AudioContext`, with a clock that a test moves. */
export class FakeAudioContext {
  /** Every context made since a test emptied the list. */
  static made: FakeAudioContext[] = [];

  currentTime = 0;
  state = 'running';
  destination = {};
  sources: FakeSource[] = [];

  constructor() {
    FakeAudioContext.made.push(this);
  }

  resume() {
    return Promise.resolve();
  }

  close() {
    this.state = 'closed';
    return Promise.resolve();
  }

  createBuffer(_channels: number, frames: number) {
    const data = new Float32Array(frames);
    return { data, getChannelData: () => data };
  }

  createBufferSource() {
    const source = new FakeSource();
    this.sources.push(source);
    return source;
  }
}

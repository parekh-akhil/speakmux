/** A WebSocket for the tests of live transcription and of conversations. */

type Sent = {
  type: string;
  audio?: string;
  session?: { type?: string; audio: { input: unknown } };
  item_id?: string;
  audio_end_ms?: number;
};

/** A WebSocket whose other side is the test. */
export class FakeSocket {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSED = 3;
  static made: FakeSocket[] = [];

  readyState = FakeSocket.CONNECTING;
  sent: Sent[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((message: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;

  readonly url: string | URL;

  constructor(url: string | URL) {
    this.url = url;
    FakeSocket.made.push(this);
  }

  send(text: string) {
    this.sent.push(JSON.parse(text) as Sent);
  }

  close() {
    this.readyState = FakeSocket.CLOSED;
  }

  /** The gateway takes the connection. */
  open() {
    this.readyState = FakeSocket.OPEN;
    this.onopen?.();
  }

  /** The gateway ends it, or never took it. */
  lose() {
    this.readyState = FakeSocket.CLOSED;
    this.onclose?.();
  }

  says(event: object) {
    if (this.readyState === FakeSocket.OPEN) this.onmessage?.({ data: JSON.stringify(event) });
  }

  /** `groq` has opened the session, at 36 dollars an hour: a cent a second. */
  updated() {
    this.says({
      type: 'session.updated',
      speakmux: {
        provider: 'groq',
        model: 'live-1',
        attempts: 'busy/live-1 provider_quota, groq/live-1 ok',
        cost: { usd_per_hour: 36, price_as_of: '2026-12-24' },
      },
    });
  }

  partial(transcript: string, id?: string) {
    this.says({ type: 'speakmux.transcript.partial', item_id: id, transcript });
  }

  delta(id: string, delta: string) {
    this.says({
      type: 'conversation.item.input_audio_transcription.delta',
      item_id: id,
      delta,
    });
  }

  committed(id: string) {
    this.says({ type: 'input_audio_buffer.committed', item_id: id });
  }

  completed(id: string, transcript: string) {
    this.says({
      type: 'conversation.item.input_audio_transcription.completed',
      item_id: id,
      transcript,
      speakmux: { language: 'en' },
    });
  }
}

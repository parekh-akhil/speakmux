// The live side of the fake Deepgram: a WebSocket at /deepgram/v1/listen, as
// much of one as the end-to-end tests need. It says words that may change
// after half a second of audio and the settled sentence after a second, and
// answers Finalize and CloseStream as Deepgram does.
import { createHash } from 'node:crypto';

const MAGIC = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
const TEXT = 0x1;
const BINARY = 0x2;
const CLOSE = 0x8;

/** One frame that is not masked, as a server sends it. */
function frame(kind, data) {
  const head =
    data.length < 126
      ? Buffer.from([0x80 | kind, data.length])
      : Buffer.from([0x80 | kind, 126, data.length >> 8, data.length & 0xff]);
  return Buffer.concat([head, data]);
}

/** Gives `onFrame` each whole frame of what a client sends. */
function reader(onFrame) {
  let held = Buffer.alloc(0);
  return (chunk) => {
    held = Buffer.concat([held, chunk]);
    for (;;) {
      if (held.length < 2) return;
      let size = held[1] & 0x7f;
      let at = 2;
      if (size === 126) {
        if (held.length < 4) return;
        size = held.readUInt16BE(2);
        at = 4;
      } else if (size === 127) {
        if (held.length < 10) return;
        size = Number(held.readBigUInt64BE(2));
        at = 10;
      }
      if (held.length < at + 4 + size) return;
      const mask = held.subarray(at, at + 4);
      const data = held
        .subarray(at + 4, at + 4 + size)
        .map((byte, index) => byte ^ mask[index % 4]);
      onFrame(held[0] & 0x0f, Buffer.from(data));
      held = held.subarray(at + 4 + size);
    }
  };
}

/** Answers the request for a WebSocket on `socket`; `sentence` is what it hears. */
export function listenLive(request, socket, sentence) {
  const url = new URL(request.url ?? '/', 'http://fake');
  if (url.pathname !== '/deepgram/v1/listen') {
    socket.end('HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n');
    return;
  }
  const second = Number(url.searchParams.get('sample_rate')) * 2;
  const key = createHash('sha1').update(`${request.headers['sec-websocket-key']}${MAGIC}`);
  socket.write(
    'HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\nconnection: Upgrade\r\n' +
      `sec-websocket-accept: ${key.digest('base64')}\r\n\r\n`,
  );
  const say = (message) => socket.write(frame(TEXT, Buffer.from(JSON.stringify(message))));
  const results = (transcript, more = {}) =>
    say({
      type: 'Results',
      start: 0,
      duration: 1,
      is_final: false,
      speech_final: false,
      channel: { alternatives: [{ transcript, confidence: 0.98, words: [] }] },
      ...more,
    });
  let heard = 0;
  const read = reader((kind, data) => {
    if (kind === BINARY) {
      const before = heard;
      heard += data.length;
      const passes = (mark) => before < mark && heard >= mark;
      if (passes(second / 2)) results(sentence.split(' ').slice(0, 3).join(' '));
      if (passes(second)) results(sentence, { is_final: true, speech_final: true });
    } else if (kind === TEXT) {
      const { type } = JSON.parse(data.toString('utf8'));
      if (type === 'Finalize') results('', { is_final: true, from_finalize: true });
      if (type === 'CloseStream') {
        say({ type: 'Metadata', request_id: '00000000-0000-4000-8000-000000000001' });
        socket.end(frame(CLOSE, Buffer.from([0x03, 0xe8])));
      }
    } else if (kind === CLOSE) {
      socket.end(frame(CLOSE, data));
    }
  });
  socket.on('data', read);
  socket.on('error', () => socket.destroy());
}

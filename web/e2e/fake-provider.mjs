// A speech provider for the end-to-end tests, so they need no key and call
// no real service. It speaks the OpenAI audio format, as the gateway's
// `openai_compatible` adapter expects:
//
// - POST /v1/audio/speech answers one second of a quiet tone as WAV.
// - POST /v1/audio/transcriptions answers a fixed English sentence.
// - GET /v1/models answers an empty list, so a key test passes.
// - Any request under /busy/ answers 429, so a route can fall back.
//
// Run: node e2e/fake-provider.mjs [port]
import { createServer } from 'node:http';

const port = Number(process.argv[2] ?? 18081);

function tone(seconds = 1, rate = 24000) {
  const samples = Math.round(seconds * rate);
  const buffer = Buffer.alloc(44 + samples * 2);
  buffer.write('RIFF', 0);
  buffer.writeUInt32LE(36 + samples * 2, 4);
  buffer.write('WAVEfmt ', 8);
  buffer.writeUInt32LE(16, 16);
  buffer.writeUInt16LE(1, 20);
  buffer.writeUInt16LE(1, 22);
  buffer.writeUInt32LE(rate, 24);
  buffer.writeUInt32LE(rate * 2, 28);
  buffer.writeUInt16LE(2, 32);
  buffer.writeUInt16LE(16, 34);
  buffer.write('data', 36);
  buffer.writeUInt32LE(samples * 2, 40);
  for (let index = 0; index < samples; index += 1) {
    const value = Math.sin((2 * Math.PI * 440 * index) / rate) * 0.1;
    buffer.writeInt16LE(Math.round(value * 0x7fff), 44 + index * 2);
  }
  return buffer;
}

const SPEECH = tone();

const server = createServer((request, response) => {
  const chunks = [];
  request.on('data', (chunk) => chunks.push(chunk));
  request.on('end', () => {
    const url = request.url ?? '/';
    if (url.startsWith('/busy/')) {
      response.writeHead(429, { 'content-type': 'application/json', 'retry-after': '30' });
      response.end(JSON.stringify({ error: { message: 'rate limited', type: 'rate_limit' } }));
      return;
    }
    if (request.method === 'GET' && url.endsWith('/models')) {
      response.writeHead(200, { 'content-type': 'application/json' });
      response.end(JSON.stringify({ object: 'list', data: [] }));
      return;
    }
    if (request.method === 'POST' && url.endsWith('/audio/speech')) {
      response.writeHead(200, { 'content-type': 'audio/wav' });
      response.end(SPEECH);
      return;
    }
    if (request.method === 'POST' && url.endsWith('/audio/transcriptions')) {
      const body = Buffer.concat(chunks).toString('latin1');
      const words = body.includes('name="timestamp_granularities[]"');
      const text = ' What is the weather in Mumbai today?';
      const answer = {
        task: 'transcribe',
        language: 'english',
        duration: 3.6,
        text,
        segments: [{ id: 0, start: 0, end: 3.6, text }],
      };
      if (words) {
        answer.words = text
          .trim()
          .split(' ')
          .map((word, index) => ({ word, start: index * 0.5, end: index * 0.5 + 0.4 }));
      }
      response.writeHead(200, { 'content-type': 'application/json' });
      response.end(JSON.stringify(answer));
      return;
    }
    response.writeHead(404, { 'content-type': 'application/json' });
    response.end(
      JSON.stringify({ error: { message: 'not found', type: 'invalid_request_error' } }),
    );
  });
});

server.listen(port, '127.0.0.1', () => {
  process.stdout.write(`fake provider on http://127.0.0.1:${port}\n`);
});

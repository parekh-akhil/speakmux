// A speech provider for the end-to-end tests, so they need no key and call
// no real service. It speaks the OpenAI audio format, as the gateway's
// `openai_compatible` adapter expects:
//
// - POST /v1/audio/speech answers one second of a quiet tone as WAV.
// - POST /v1/audio/transcriptions answers a fixed English sentence.
// - GET /v1/models lists whisper-small, whisper-large-v3 and piper-en, so a
//   key test passes and shows the models the key can use.
// - POST /v1/chat/completions streams a fixed answer of two sentences, as a
//   language model for a voice agent.
// - Any request under /busy/ answers 429, so a route can fall back.
// - Under /deepgram/v1/, Deepgram's API: POST listen answers the same
//   sentence, POST speak the tone, GET projects one project, whose models
//   are nova-3 and two voices of aura-2. A WebSocket at listen hears live
//   audio (fake-deepgram.mjs).
// - Under /gemini/v1beta/, Gemini's API: POST interactions answers the tone
//   when the request asks for audio and the sentence otherwise, GET models
//   two of Gemini's speech models and a chat model.
//
// Run: node e2e/fake-provider.mjs [port]
import { createServer } from 'node:http';
import { listenLive } from './fake-deepgram.mjs';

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
const SENTENCE = 'What is the weather in Mumbai today?';

/** Answers `body` as JSON with `status`. */
function json(response, body, status = 200) {
  response.writeHead(status, { 'content-type': 'application/json' });
  response.end(JSON.stringify(body));
}

/** Deepgram's answer to a transcription, as its documentation shows it. */
function deepgramListened() {
  const words = SENTENCE.split(' ').map((word, index) => ({
    word: word.toLowerCase().replace(/[^a-z]/g, ''),
    punctuated_word: word,
    start: index * 0.5,
    end: index * 0.5 + 0.4,
    confidence: 0.98,
  }));
  return {
    metadata: { request_id: '00000000-0000-4000-8000-000000000001', duration: 3.6 },
    results: {
      channels: [
        {
          detected_language: 'en',
          alternatives: [{ transcript: SENTENCE, confidence: 0.98, words }],
        },
      ],
    },
  };
}

/** A completed Gemini interaction whose output is `content`. */
function geminiInteraction(content) {
  return {
    id: 'interactions/fake',
    status: 'completed',
    steps: [{ id: 'step_001', type: 'model_output', content }],
  };
}

/** Answers a request under /deepgram/ or /gemini/; whether it did. */
function service(request, response, url, body) {
  const path = url.split('?')[0];
  if (path.startsWith('/deepgram/v1/')) {
    if (request.method === 'GET' && path.endsWith('/projects')) {
      json(response, { projects: [{ project_id: 'e2e', name: 'End to end' }] });
    } else if (request.method === 'GET' && path.endsWith('/projects/e2e/models')) {
      json(response, {
        stt: [{ name: 'general', canonical_name: 'nova-3-general', architecture: 'nova-3' }],
        tts: [
          { name: 'thalia', canonical_name: 'aura-2-thalia-en', architecture: 'aura-2' },
          { name: 'asteria', canonical_name: 'aura-2-asteria-en', architecture: 'aura-2' },
        ],
      });
    } else if (request.method === 'POST' && path.endsWith('/listen')) {
      json(response, deepgramListened());
    } else if (request.method === 'POST' && path.endsWith('/speak')) {
      response.writeHead(200, { 'content-type': 'audio/wav' });
      response.end(SPEECH);
    } else {
      json(response, { err_code: 'NOT_FOUND', err_msg: 'not found' }, 404);
    }
    return true;
  }
  if (path.startsWith('/gemini/v1beta/')) {
    if (request.method === 'GET' && path.endsWith('/models')) {
      json(response, {
        models: [
          { name: 'models/gemini-3.5-transcribe' },
          { name: 'models/gemini-3.8-flash-tts' },
          { name: 'models/gemini-3.5-flash' },
        ],
      });
    } else if (request.method === 'POST' && path.endsWith('/interactions')) {
      const asked = body.toString('utf8');
      json(
        response,
        asked.includes('"response_format"')
          ? geminiInteraction([
              { type: 'audio', data: SPEECH.toString('base64'), mime_type: 'audio/wav' },
            ])
          : geminiInteraction([{ type: 'text', text: SENTENCE }]),
      );
    } else {
      json(response, { error: { code: 404, message: 'not found', status: 'NOT_FOUND' } }, 404);
    }
    return true;
  }
  return false;
}

const server = createServer((request, response) => {
  const chunks = [];
  request.on('data', (chunk) => chunks.push(chunk));
  request.on('end', () => {
    const url = request.url ?? '/';
    if (service(request, response, url, Buffer.concat(chunks))) return;
    if (url.startsWith('/busy/')) {
      response.writeHead(429, { 'content-type': 'application/json', 'retry-after': '30' });
      response.end(JSON.stringify({ error: { message: 'rate limited', type: 'rate_limit' } }));
      return;
    }
    if (request.method === 'GET' && url.endsWith('/models')) {
      response.writeHead(200, { 'content-type': 'application/json' });
      response.end(
        JSON.stringify({
          object: 'list',
          data: [{ id: 'whisper-small' }, { id: 'whisper-large-v3' }, { id: 'piper-en' }],
        }),
      );
      return;
    }
    if (request.method === 'POST' && url.endsWith('/audio/speech')) {
      response.writeHead(200, { 'content-type': 'audio/wav' });
      response.end(SPEECH);
      return;
    }
    if (request.method === 'POST' && url.endsWith('/chat/completions')) {
      response.writeHead(200, { 'content-type': 'text/event-stream' });
      for (const content of ['It is warm ', 'in Mumbai today. ', 'Take some water with you.']) {
        response.write(
          `data: ${JSON.stringify({ choices: [{ index: 0, delta: { content } }] })}\n\n`,
        );
      }
      response.end('data: [DONE]\n\n');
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

server.on('upgrade', (request, socket) => listenLive(request, socket, SENTENCE));

server.listen(port, '127.0.0.1', () => {
  process.stdout.write(`fake provider on http://127.0.0.1:${port}\n`);
});

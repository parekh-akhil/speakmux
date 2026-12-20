/**
 * The code that connects an app: a request for speech and one for a
 * transcription, in Python and JavaScript with the OpenAI library and with
 * curl. The key is read from an environment variable, never written in.
 */

/** The languages a snippet is shown in. */
export type Language = 'python' | 'javascript' | 'curl';

/** The variable the snippets read the key from. */
export const KEY_VARIABLE = 'SPEAKMUX_GATEWAY_KEY';

/** What a snippet names: the address and a route of each kind. */
export interface Target {
  /** The address of the API, ending in `/v1`. */
  base: string;
  /** A text-to-speech route. */
  speak: string;
  /** A speech-to-text route. */
  listen: string;
}

/** The snippet in `language` for `target`. */
export function snippet(language: Language, target: Target): string {
  const { base, speak, listen } = target;
  switch (language) {
    case 'python':
      return [
        'import os',
        'from openai import OpenAI',
        '',
        `client = OpenAI(base_url="${base}", api_key=os.environ["${KEY_VARIABLE}"])`,
        '',
        'speech = client.audio.speech.create(',
        `    model="${speak}", voice="troy", input="Hello!")`,
        'speech.write_to_file("hello.wav")',
        '',
        'with open("hello.wav", "rb") as audio:',
        '    text = client.audio.transcriptions.create(',
        `        model="${listen}", file=audio)`,
        'print(text.text)',
      ].join('\n');
    case 'javascript':
      return [
        "import fs from 'node:fs';",
        "import OpenAI from 'openai';",
        '',
        `const client = new OpenAI({ baseURL: '${base}', apiKey: process.env.${KEY_VARIABLE} });`,
        '',
        'const speech = await client.audio.speech.create({',
        `  model: '${speak}', voice: 'troy', input: 'Hello!' });`,
        "fs.writeFileSync('hello.wav', Buffer.from(await speech.arrayBuffer()));",
        '',
        'const text = await client.audio.transcriptions.create({',
        `  model: '${listen}', file: fs.createReadStream('hello.wav') });`,
        'console.log(text.text);',
      ].join('\n');
    case 'curl':
      return [
        `curl ${base}/audio/speech \\`,
        `  -H "Authorization: Bearer $${KEY_VARIABLE}" \\`,
        '  -H "Content-Type: application/json" \\',
        `  -d '{"model": "${speak}", "voice": "troy", "input": "Hello!"}' \\`,
        '  --fail-with-body -o hello.wav',
        '',
        `curl ${base}/audio/transcriptions \\`,
        `  -H "Authorization: Bearer $${KEY_VARIABLE}" \\`,
        `  -F model=${listen} -F file=@hello.wav`,
      ].join('\n');
  }
}

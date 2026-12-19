/** Code that makes the same request from an app. It never holds a real key. */
export function speechSnippet(origin: string, model: string, voice: string, input: string): string {
  const body = JSON.stringify({ model, voice, input });
  const quoted = body.replace(/'/g, `'\\''`);
  return [
    `curl ${origin}/v1/audio/speech \\`,
    `  -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY" \\`,
    `  -H "Content-Type: application/json" \\`,
    `  -d '${quoted}' \\`,
    `  --fail-with-body -o speech.wav`,
  ].join('\n');
}

/**
 * The cloned voices of the test gateway: made, listed and deleted as the
 * admin API does. Without `able`, no service can make one.
 */
import { http, HttpResponse } from 'msw';
import type { ClonedVoice, CloningService } from '../api/admin';

const GNANI: CloningService = {
  name: 'gnani',
  model: 'gnani/vachana-vc-v1',
  min_seconds: 5,
  max_seconds: 30,
  formats: ['wav', 'mp3'],
};

function initial() {
  return {
    able: true,
    voices: [] as ClonedVoice[],
    /** What the forms held, in order. */
    asked: [] as Record<string, string>[],
    /** Why the next voice is not made. */
    refusal: null as string | null,
  };
}

export let clonedVoices = initial();

export function resetClonedVoices() {
  clonedVoices = initial();
}

export const clonedVoiceHandlers = [
  http.get('*/admin/api/cloned-voices', () =>
    HttpResponse.json({
      services: clonedVoices.able ? [GNANI] : [],
      voices: clonedVoices.voices,
    }),
  ),
  http.post('*/admin/api/cloned-voices', async ({ request }) => {
    // Read as text: the file of a form never arrives whole in this browser.
    const body = await request.text();
    const fields = [...body.matchAll(/name="(\w+)"(?:; filename="([^"]*)")?[^\n]*\r\n/g)];
    const asked: Record<string, string> = {};
    for (const field of fields) {
      const [head, name = '', file] = field;
      const rest = body.slice(field.index + head.length + 2);
      asked[name] = file ?? rest.slice(0, rest.indexOf('\r\n'));
    }
    clonedVoices.asked.push(asked);
    if (clonedVoices.refusal !== null) {
      const error = {
        message: clonedVoices.refusal,
        type: 'api_error',
        param: null,
        code: 'cloning_failed',
      };
      return HttpResponse.json({ error }, { status: 502 });
    }
    const voice: ClonedVoice = {
      id: clonedVoices.voices.length + 1,
      name: asked.name ?? '',
      service: GNANI.name,
      model: GNANI.model,
      created_at: 1_766_160_000,
    };
    clonedVoices.voices.push(voice);
    return HttpResponse.json(voice, { status: 201 });
  }),
  http.delete('*/admin/api/cloned-voices/:id', ({ params }) => {
    clonedVoices.voices = clonedVoices.voices.filter((voice) => voice.id !== Number(params.id));
    return new HttpResponse(null, { status: 204 });
  }),
];

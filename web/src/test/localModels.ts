/**
 * The speech models of this computer, of the fake gateway in `gateway.ts`.
 * A test moves a download on by changing `localModels.list`.
 */
import { http, HttpResponse } from 'msw';
import type { LocalModel, LocalModelList } from '../api/admin';

function model(changes: Partial<LocalModel>): LocalModel {
  return {
    name: 'whisper-turbo',
    title: 'Whisper large-v3-turbo by OpenAI',
    side: 'stt',
    about: 'English with names and punctuation, and good Hindi.',
    download_bytes: 564_000_000,
    disk_bytes: 1_037_000_000,
    memory_bytes: 1_800_000_000,
    received_bytes: 0,
    state: 'absent',
    problem: null,
    license: {
      name: 'MIT',
      url: 'https://example.com/licence',
      about: 'You may use it for anything.',
    },
    ...changes,
  };
}

function initial() {
  return {
    list: {
      built_in: true,
      folder: '/srv/speakmux/models',
      free_bytes: 42_000_000_000 as number | null,
      models: [
        model({}),
        model({
          name: 'supertonic-3',
          title: 'Supertonic 3 by Supertone',
          side: 'tts',
          about: 'Speech in English and Hindi, in ten voices.',
          state: 'ready',
        }),
      ],
    } satisfies LocalModelList as LocalModelList,
    /** What was asked for, in order. */
    asked: [] as string[],
    /** Why the next download or removal is refused. */
    refusal: null as string | null,
  };
}

export let localModels = initial();

/** Puts the models back as a test finds them. */
export function resetLocalModels() {
  localModels = initial();
}

/** Changes the model `name`. */
export function setLocalModel(name: string, changes: Partial<LocalModel>) {
  const { list } = localModels;
  localModels.list = {
    ...list,
    models: list.models.map((found) => (found.name === name ? { ...found, ...changes } : found)),
  };
}

function refused() {
  const message = localModels.refusal;
  return HttpResponse.json(
    { error: { message, type: 'server_error', param: null, code: 'model_files_failed' } },
    { status: 500 },
  );
}

export const localModelHandlers = [
  http.get('*/admin/api/local-models', () => HttpResponse.json(localModels.list)),
  http.post('*/admin/api/local-models/:name/download', async ({ params, request }) => {
    const { license } = (await request.json()) as { license: string };
    localModels.asked.push(`download ${String(params.name)} ${license}`);
    if (localModels.refusal) return refused();
    setLocalModel(String(params.name), { state: 'downloading', received_bytes: 141_000_000 });
    return HttpResponse.json(localModels.list.models[0], { status: 202 });
  }),
  http.delete('*/admin/api/local-models/:name', ({ params }) => {
    localModels.asked.push(`remove ${String(params.name)}`);
    if (localModels.refusal) return refused();
    setLocalModel(String(params.name), { state: 'absent', received_bytes: 0 });
    return new HttpResponse(null, { status: 204 });
  }),
];

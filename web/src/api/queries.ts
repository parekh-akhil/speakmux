/**
 * The server data the pages read, through TanStack Query.
 */
import { queryOptions, useQuery } from '@tanstack/react-query';
import { health, listModels, listVoices } from './gateway';

/** How often the page checks that the gateway still answers. */
const HEALTH_INTERVAL_MS = 10_000;

/** Whether the gateway answers, checked again while the page is visible. */
export function useHealth() {
  return useQuery({
    queryKey: ['health'],
    queryFn: ({ signal }) => health(signal),
    refetchInterval: HEALTH_INTERVAL_MS,
    refetchIntervalInBackground: false,
    retry: false,
  });
}

const modelsOptions = queryOptions({
  queryKey: ['models'],
  queryFn: ({ signal }) => listModels(signal),
  staleTime: 60_000,
});

/** The models of one kind, routes first. */
export function useModels(kind: 'stt' | 'tts') {
  return useQuery({
    ...modelsOptions,
    select: (models) => models.filter((model) => model.kinds.includes(kind)),
  });
}

/** The voices of a text-to-speech model, when one is chosen. */
export function useVoices(model: string | null) {
  return useQuery({
    queryKey: ['voices', model],
    queryFn: ({ signal }) => listVoices(model ?? '', signal),
    enabled: model !== null && model !== '',
    staleTime: 60_000,
  });
}

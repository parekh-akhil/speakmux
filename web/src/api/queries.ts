/**
 * The server data the pages read, through TanStack Query. Each query is keyed
 * by whether a gateway key is set, never by the key itself, so the key does
 * not end up in the query cache's keys.
 */
import { queryOptions, useQuery } from '@tanstack/react-query';
import { health, listModels, listVoices } from './gateway';
import { useGatewayKey } from './key';

/** How often the page checks that the gateway still answers. */
export const HEALTH_INTERVAL_MS = 10_000;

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

function modelsOptions(key: string | null) {
  return queryOptions({
    queryKey: ['models', key !== null],
    queryFn: ({ signal }) => listModels(key, signal),
    staleTime: 60_000,
  });
}

/** The models of one kind, routes first. */
export function useModels(kind: 'stt' | 'tts') {
  const { key } = useGatewayKey();
  return useQuery({
    ...modelsOptions(key),
    select: (models) => models.filter((model) => model.kinds.includes(kind)),
  });
}

/** The voices of a text-to-speech model, when one is chosen. */
export function useVoices(model: string | null) {
  const { key } = useGatewayKey();
  return useQuery({
    queryKey: ['voices', model, key !== null],
    queryFn: ({ signal }) => listVoices(model ?? '', key, signal),
    enabled: model !== null && model !== '',
    staleTime: 60_000,
  });
}

/**
 * The server data the pages read, through TanStack Query.
 */
import { queryOptions, useQuery } from '@tanstack/react-query';
import { localModelsQuery, servicesQuery, useSignedIn, type Service } from './admin';
import { health, listModels, listVoices, type ModelKind } from './gateway';
import { splitTarget } from './names';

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

/**
 * Says whether a model of a service can be used. One for this computer that is
 * not downloaded answers nothing yet. `isLoading` until the page knows which
 * are here; when that cannot be read, every model counts as usable.
 */
export function useDownloaded(services: Service[] | undefined) {
  const onThisComputer = (services ?? []).filter((service) => service.kind === 'local');
  const local = useQuery({ ...localModelsQuery, enabled: onThisComputer.length > 0 });
  const absent = new Set(
    (local.data?.models ?? [])
      .filter((model) => model.state !== 'ready')
      .map((model) => model.name),
  );
  return {
    isLoading: local.isLoading,
    isHere: (service: string, model: string) =>
      !absent.has(model) || !onThisComputer.some((found) => found.name === service),
  };
}

/**
 * The models of one kind that can be used, routes first. A route is always
 * there: another of its services may answer.
 */
export function useModels(kind: ModelKind) {
  const signedIn = useSignedIn();
  const services = useQuery({ ...servicesQuery, enabled: signedIn });
  const { isLoading, isHere } = useDownloaded(services.data);
  const models = useQuery(modelsOptions);
  const waits = models.isPending || services.isLoading || isLoading;
  const data = models.data?.filter((model) => {
    const { entry, model: name } = splitTarget(model.id);
    return model.kinds.includes(kind) && (model.isRoute || isHere(entry, name));
  });
  return {
    data: waits ? undefined : data,
    isPending: waits && !models.isError,
    isError: models.isError,
    error: models.error,
  };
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

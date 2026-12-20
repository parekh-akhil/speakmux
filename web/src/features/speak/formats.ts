/**
 * The speech formats Speak offers: those every chosen model can answer in,
 * as the gateway's routes and services list them.
 */
import type { Route, Service } from '../../api/admin';
import { splitTarget } from '../../api/names';

/**
 * The formats `model` can answer in, or null when any may be asked of it:
 * its service lists none, or the page has not read the lists.
 */
export function formatsOf(
  model: string,
  routes: Route[] | undefined,
  services: Service[] | undefined,
): string[] | null {
  const route = routes?.find((found) => found.name === model);
  if (route) return route.formats.length > 0 ? route.formats : null;
  const { entry, model: id } = splitTarget(model);
  const listed = services
    ?.find((service) => service.name === entry)
    ?.models.find((found) => found.id === id && found.side === 'tts');
  return listed && listed.formats.length > 0 ? listed.formats : null;
}

/** The formats each of `models` can answer in, or null when any may be asked. */
export function sharedFormats(
  models: string[],
  routes: Route[] | undefined,
  services: Service[] | undefined,
): string[] | null {
  let shared: string[] | null = null;
  for (const model of models) {
    const formats = formatsOf(model, routes, services);
    if (formats === null) continue;
    shared = shared === null ? formats : shared.filter((format) => formats.includes(format));
  }
  return shared;
}

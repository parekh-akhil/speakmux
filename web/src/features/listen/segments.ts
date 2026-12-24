/**
 * What a model can do with a recording, as the gateway's routes and services
 * say: whether it takes one at all, and whether it gives the timed segments
 * of its transcription. Gemini gives word timings and no segments, so a
 * request to it must not ask for segments, which a plain detailed answer
 * does by default.
 */
import type { Route, Service } from '../../api/admin';
import { splitTarget } from '../../api/names';

/** Whether `model` gives segments; true when the page has not read the lists. */
export function givesSegments(
  model: string,
  routes: Route[] | undefined,
  services: Service[] | undefined,
): boolean {
  return find(model, routes, services)?.segments ?? true;
}

/**
 * Whether `model` transcribes a finished recording; true when the page has
 * not read the lists. A model for live audio only does not.
 */
export function takesClips(
  model: string,
  routes: Route[] | undefined,
  services: Service[] | undefined,
): boolean {
  return find(model, routes, services)?.clips ?? true;
}

/** Whether `model` transcribes speech while it is spoken; false until the lists are read. */
export function hearsLive(
  model: string,
  routes: Route[] | undefined,
  services: Service[] | undefined,
): boolean {
  return find(model, routes, services)?.live ?? false;
}

/** What the gateway says of `model`, a route or a service's own model. */
function find(model: string, routes: Route[] | undefined, services: Service[] | undefined) {
  const route = routes?.find((found) => found.name === model);
  if (route) return route;
  const { entry, model: id } = splitTarget(model);
  return services
    ?.find((service) => service.name === entry)
    ?.models.find((found) => found.id === id && found.side === 'stt');
}

/**
 * Whether a model gives a transcription's timed segments, as the gateway's
 * routes and services say. Gemini gives word timings and no segments, so a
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
  const route = routes?.find((found) => found.name === model);
  if (route) return route.segments;
  const { entry, model: id } = splitTarget(model);
  const listed = services
    ?.find((service) => service.name === entry)
    ?.models.find((found) => found.id === id && found.side === 'stt');
  return listed?.segments ?? true;
}

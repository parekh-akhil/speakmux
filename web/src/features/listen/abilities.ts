/**
 * What a model can do with a recording, as the gateway's routes and services
 * say: whether it takes one at all, and which times of its transcription it
 * gives. Many give none: Gnani, OpenAI and the models on this computer
 * return the text alone. Gemini gives the time of each word and no segments.
 * A request must ask only for what the model gives.
 */
import type { Route, Service } from '../../api/admin';
import { splitTarget } from '../../api/names';

/** What a model tells of the times in a recording. */
export interface Timings {
  /** Whether it gives timed segments, whichever service of a route answers. */
  segments: boolean;
  /** Which services of a route give the time of each word; for a model, all or none. */
  words: 'all' | 'some' | 'none';
}

/**
 * The timings of `model` for a request in `language`, for which a route may
 * name another route to run it; undefined when the page has not read the lists.
 */
export function timingsOf(
  model: string,
  language: string | undefined,
  routes: Route[] | undefined,
  services: Service[] | undefined,
): Timings | undefined {
  const found = find(chosenFor(model, language, routes), routes, services);
  if (!found) return undefined;
  const { segments, words } = found;
  return { segments, words: typeof words === 'boolean' ? (words ? 'all' : 'none') : words };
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

/**
 * The route that runs a request to `model` in `language`: the one its
 * `languages` has for the whole code, else for its first part, else itself.
 */
function chosenFor(model: string, language: string | undefined, routes: Route[] | undefined) {
  const languages = Object.entries(routes?.find((found) => found.name === model)?.languages ?? {});
  const named = (code: string | undefined) =>
    languages.find(([key]) => key.toLowerCase() === code?.toLowerCase())?.[1];
  return named(language) ?? named(language?.split('-')[0]) ?? model;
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

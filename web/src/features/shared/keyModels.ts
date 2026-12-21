/**
 * What the last test of a service's keys says about a model: whether a key
 * of the service may use it. A test of a key reads the models the service
 * lists for that key; a service that gives every key the same list (Gemini)
 * says nothing about one key.
 */
import type { Service } from '../../api/admin';

/** What the keys of a service may do with a model. */
export type Offer = 'can_use' | 'not_offered' | 'unknown';

type Side = 'stt' | 'tts';

/**
 * Whether the keys of `service` that are on may use `model` on `side`:
 * `can_use` when one of their last lists has it, `not_offered` when every
 * one of them has a list and none has it, and `unknown` otherwise.
 */
export function offerOf(service: Service, model: string, side: Side): Offer {
  const on = service.keys.filter((key) => key.on);
  const lists = on.flatMap((key) => (key.models?.per_key ? [key.models.models] : []));
  if (lists.length === 0) return 'unknown';
  const has = lists.some((list) =>
    list.some((offered) => offered.id === model && (offered.side == null || offered.side === side)),
  );
  if (has) return 'can_use';
  return lists.length === on.length ? 'not_offered' : 'unknown';
}

/** The models the last tests of the keys of `service` listed for `side`, none twice. */
export function listedFor(service: Service, side: Side): string[] {
  const found = new Set<string>();
  for (const key of service.keys) {
    for (const offered of key.models?.models ?? []) {
      if (offered.side == null || offered.side === side) found.add(offered.id);
    }
  }
  return [...found];
}

/** Orders `models` with those the service's keys may use first, then unknown, then the rest. */
export function byOffer(service: Service, side: Side, models: string[]): string[] {
  const rank: Record<Offer, number> = { can_use: 0, unknown: 1, not_offered: 2 };
  return [...models].sort(
    (a, b) => rank[offerOf(service, a, side)] - rank[offerOf(service, b, side)],
  );
}

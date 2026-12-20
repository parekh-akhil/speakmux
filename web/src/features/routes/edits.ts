/**
 * Changes to routes made on the page and not saved yet, and the routes as
 * they will be once they are: the page shows the routes with the changes
 * made, and Save sends them in one batch.
 */
import type { Change, Route } from '../../api/admin';

/** A change the Routes page makes. */
export type RouteChange = Extract<
  Change,
  { op: 'move_step' | 'move_target' | 'switch' | 'route_display_name' }
>;

/** The routes with `changes` made, in order. */
export function preview(routes: Route[], changes: RouteChange[]): Route[] {
  const shown = routes.map((route) => ({
    ...route,
    steps: route.steps.map((step) => ({ ...step, targets: [...step.targets] })),
  }));
  for (const change of changes) {
    const route = shown.find((found) => found.name === change.route);
    if (!route) continue;
    switch (change.op) {
      case 'move_step':
        move(route.steps, change.from, change.to);
        break;
      case 'move_target': {
        const step = route.steps[change.step];
        if (step) move(step.targets, change.from, change.to);
        break;
      }
      case 'switch':
        route[change.switch] = change.on;
        break;
      case 'route_display_name':
        route.display_name = change.display_name ?? null;
        break;
    }
  }
  return shown;
}

/**
 * `changes` with `next` added. A switch or a name replaces an earlier one
 * of the same route, and goes away when it gives back what `routes` has.
 */
export function add(routes: Route[], changes: RouteChange[], next: RouteChange): RouteChange[] {
  if (next.op === 'move_step' || next.op === 'move_target') return [...changes, next];
  const same = (change: RouteChange) =>
    change.route === next.route &&
    change.op === next.op &&
    (change.op !== 'switch' || next.op !== 'switch' || change.switch === next.switch);
  const kept = changes.filter((change) => !same(change));
  const saved = routes.find((route) => route.name === next.route);
  const unchanged =
    next.op === 'switch'
      ? saved?.[next.switch] === next.on
      : (saved?.display_name ?? null) === (next.display_name ?? null);
  return unchanged ? kept : [...kept, next];
}

function move<T>(list: T[], from: number, to: number) {
  if (from < 0 || from >= list.length || to < 0 || to >= list.length) return;
  const [item] = list.splice(from, 1) as [T];
  list.splice(to, 0, item);
}

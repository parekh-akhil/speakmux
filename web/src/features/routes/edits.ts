/**
 * Changes made on the Routes page and not saved yet, and the routes, voices
 * and language settings as they will be once they are: the page shows them
 * with the changes made, and Save sends every change in one batch.
 */
import type { AliasItem, Change, Route, VoiceSettings } from '../../api/admin';

/** A change to one route. */
export type RouteChange = Extract<
  Change,
  {
    op:
      | 'move_step'
      | 'move_target'
      | 'add_target'
      | 'replace_target'
      | 'switch'
      | 'route_display_name'
      | 'route_voice'
      | 'route_language';
  }
>;

/** A change to the voice aliases or the language settings. */
export type VoiceChange = Extract<
  Change,
  {
    op:
      | 'add_alias'
      | 'remove_alias'
      | 'rename_alias'
      | 'alias_voice'
      | 'alias_display_name'
      | 'language';
  }
>;

/** A change the Routes page makes. */
export type PageChange = RouteChange | VoiceChange;

function isRouteChange(change: PageChange): change is RouteChange {
  return 'route' in change;
}

/** The routes with `changes` made, in order. */
export function preview(routes: Route[], changes: PageChange[]): Route[] {
  const shown = routes.map((route) => ({
    ...route,
    steps: route.steps.map((step) => ({ ...step, targets: [...step.targets] })),
  }));
  for (const change of changes) {
    if (change.op === 'rename_alias') {
      for (const route of shown) {
        if (route.default_voice === change.from) route.default_voice = change.to;
      }
      continue;
    }
    if (!isRouteChange(change)) continue;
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
      case 'add_target': {
        const step = route.steps[change.step];
        if (step && !step.targets.includes(change.target)) step.targets.push(change.target);
        break;
      }
      case 'replace_target': {
        const step = route.steps[change.step];
        if (step && change.place < step.targets.length) step.targets[change.place] = change.to;
        break;
      }
      case 'switch':
        route[change.switch] = change.on;
        break;
      case 'route_display_name':
        route.display_name = change.display_name ?? null;
        break;
      case 'route_voice':
        route.default_voice = change.voice ?? null;
        break;
      case 'route_language':
        route.default_language = change.language ?? null;
        break;
    }
  }
  return shown;
}

/** The aliases and language settings with `changes` made, in order. */
export function previewVoices(settings: VoiceSettings, changes: PageChange[]): VoiceSettings {
  let aliases: AliasItem[] = settings.aliases.map((alias) => ({
    ...alias,
    voices: alias.voices.map((voice) => ({ ...voice, languages: { ...voice.languages } })),
  }));
  const language = { ...settings.language };
  const find = (name: string) => aliases.find((alias) => alias.name === name);
  for (const change of changes) {
    switch (change.op) {
      case 'add_alias':
        aliases.push({
          name: change.name,
          display_name: change.display_name ?? null,
          voices: change.voices.map(({ target, voice }) => ({ target, voice, languages: {} })),
        });
        break;
      case 'remove_alias':
        aliases = aliases.filter((alias) => alias.name !== change.name);
        break;
      case 'rename_alias': {
        const alias = find(change.from);
        if (alias) alias.name = change.to;
        break;
      }
      case 'alias_display_name': {
        const alias = find(change.alias);
        if (alias) alias.display_name = change.display_name ?? null;
        break;
      }
      case 'alias_voice': {
        const alias = find(change.alias);
        if (!alias) break;
        const voice = change.voice ?? null;
        const found = alias.voices.find((entry) => entry.target === change.target);
        if (voice === null) alias.voices = alias.voices.filter((entry) => entry !== found);
        else if (found) found.voice = voice;
        else alias.voices.push({ target: change.target, voice, languages: {} });
        break;
      }
      case 'language':
        language[change.switch] = change.on;
        break;
      default:
        break;
    }
  }
  aliases.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  return { ...settings, aliases, language };
}

/**
 * `changes` with `next` added. A setting given a new value replaces its
 * earlier value, and goes away when it gives back what was read. Moves,
 * new aliases, renames and removals are kept in order.
 */
export function add(
  routes: Route[],
  voices: VoiceSettings | undefined,
  changes: PageChange[],
  next: PageChange,
): PageChange[] {
  const key = settingKey(next);
  if (key === null) return [...changes, next];
  const kept = changes.filter((change) => settingKey(change) !== key);
  return unchanged(routes, voices, changes, next) ? kept : [...kept, next];
}

/** What a change sets, for those that set one value; else null. */
function settingKey(change: PageChange): string | null {
  switch (change.op) {
    case 'switch':
      return `switch:${change.route}:${change.switch}`;
    case 'route_display_name':
    case 'route_voice':
    case 'route_language':
      return `${change.op}:${change.route}`;
    case 'alias_display_name':
      return `${change.op}:${change.alias}`;
    case 'alias_voice':
      return `${change.op}:${change.alias}:${change.target}`;
    case 'language':
      return `language:${change.switch}`;
    default:
      return null;
  }
}

/**
 * Whether `next` sets what the page read, with no change before it that
 * touches the same alias: then it changes nothing.
 */
function unchanged(
  routes: Route[],
  voices: VoiceSettings | undefined,
  changes: PageChange[],
  next: PageChange,
): boolean {
  const route = isRouteChange(next) ? routes.find((found) => found.name === next.route) : null;
  switch (next.op) {
    case 'switch':
      return route?.[next.switch] === next.on;
    case 'route_display_name':
      return (route?.display_name ?? null) === (next.display_name ?? null);
    case 'route_voice':
      return (route?.default_voice ?? null) === (next.voice ?? null);
    case 'route_language':
      return (route?.default_language ?? null) === (next.language ?? null);
    case 'language':
      return voices?.language[next.switch] === next.on;
    case 'alias_display_name':
    case 'alias_voice': {
      const name = next.alias;
      const touched = changes.some(
        (change) =>
          (change.op === 'add_alias' || change.op === 'remove_alias') && change.name === name,
      );
      const renamed = changes.some(
        (change) => change.op === 'rename_alias' && (change.from === name || change.to === name),
      );
      if (touched || renamed) return false;
      const alias = voices?.aliases.find((found) => found.name === name);
      if (!alias) return false;
      if (next.op === 'alias_display_name') {
        return (alias.display_name ?? null) === (next.display_name ?? null);
      }
      const voice = alias.voices.find((entry) => entry.target === next.target)?.voice ?? null;
      return voice === (next.voice ?? null);
    }
    default:
      return false;
  }
}

function move<T>(list: T[], from: number, to: number) {
  if (from < 0 || from >= list.length || to < 0 || to >= list.length) return;
  const [item] = list.splice(from, 1) as [T];
  list.splice(to, 0, item);
}

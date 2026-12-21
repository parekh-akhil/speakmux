/**
 * Ratings of Speak results, from 1 to 5, kept in this browser only. A rating
 * holds the route or model asked for, the voice, the service and model that
 * answered and the day; never the text or the audio. It helps compare voices,
 * which is what Speak is for. It is a preference and not a secret, like the
 * theme, and is never sent to the gateway.
 */
import { useSyncExternalStore } from 'react';

const RATINGS_KEY = 'speakmux.ratings';

/** The most ratings kept: the oldest go first. */
const KEPT = 500;

export interface Rating {
  /** The route or `service/model` the request named. */
  asked: string;
  /** The voice the request named. */
  voice: string;
  /** The service and model that answered, as `service/model`. */
  answered: string;
  /** The day, `YYYY-MM-DD`. */
  day: string;
  /** From 1 to 5. */
  stars: number;
}

const listeners = new Set<() => void>();

/** The last text read from storage, and the ratings it holds. */
let cache: { text: string | null; ratings: Rating[] } | null = null;

/** The text of the saved ratings, or null when there is none or storage is blocked. */
function stored(): string | null {
  try {
    return window.localStorage.getItem(RATINGS_KEY);
  } catch {
    return null;
  }
}

/** Whether `value` is a rating as this page writes one. */
function isRating(value: unknown): value is Rating {
  if (typeof value !== 'object' || value === null) return false;
  const rating = value as Record<string, unknown>;
  return (
    typeof rating.asked === 'string' &&
    typeof rating.voice === 'string' &&
    typeof rating.answered === 'string' &&
    typeof rating.day === 'string' &&
    typeof rating.stars === 'number' &&
    Number.isInteger(rating.stars) &&
    rating.stars >= 1 &&
    rating.stars <= 5
  );
}

/** Every saved rating, oldest first. One that cannot be read is left out. */
function ratings(): Rating[] {
  const text = stored();
  if (cache !== null && cache.text === text) return cache.ratings;
  let saved: unknown;
  try {
    saved = JSON.parse(text ?? '[]');
  } catch {
    saved = [];
  }
  cache = { text, ratings: Array.isArray(saved) ? saved.filter(isRating) : [] };
  return cache.ratings;
}

/** Saves `rating`, and keeps the newest {@link KEPT}. */
export function rate(rating: Rating): void {
  const next = [...ratings(), rating].slice(-KEPT);
  const text = JSON.stringify(next);
  try {
    window.localStorage.setItem(RATINGS_KEY, text);
  } catch {
    // Storage can be blocked: the rating still counts until the page is left.
  }
  cache = { text: stored(), ratings: next };
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

const NONE: Rating[] = [];

/** The saved ratings, kept up to date. */
export function useRatings(): Rating[] {
  return useSyncExternalStore(subscribe, ratings, () => NONE);
}

/** The average of the ratings of `voice` asked of `asked`, with how many. */
export function average(
  all: Rating[],
  asked: string,
  voice: string,
): { stars: number; count: number } | null {
  const matching = all.filter((rating) => rating.asked === asked && rating.voice === voice);
  if (matching.length === 0) return null;
  const total = matching.reduce((sum, rating) => sum + rating.stars, 0);
  return { stars: total / matching.length, count: matching.length };
}

/** Today on this computer's clock, `YYYY-MM-DD`. */
export function today(): string {
  const now = new Date();
  const month = String(now.getMonth() + 1).padStart(2, '0');
  const date = String(now.getDate()).padStart(2, '0');
  return `${now.getFullYear()}-${month}-${date}`;
}

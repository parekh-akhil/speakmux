/**
 * The routing headers every answer of the gateway carries (docs/api.md,
 * "Response headers"), read into values the page can show.
 */

/** One entry of `X-Speakmux-Attempts`. */
export interface Attempt {
  /** The target, as `provider/model`. */
  target: string;
  /** `ok`, or the code of the failure. */
  outcome: string;
  /** How many times in a row it happened. */
  count: number;
}

/** How a request was routed. */
export interface Routing {
  /** The provider entry that answered, when one did. */
  provider: string | null;
  /** Its model. */
  model: string | null;
  /** How long the call that answered took, in milliseconds. */
  latencyMs: number | null;
  /** Every target tried, in order. */
  attempts: Attempt[];
  /** How many more attempts the header left out. */
  more: number;
  /** Fields of the request the provider could not use. */
  ignored: string[];
}

const MORE = /^\+(\d+) more$/;
const COUNT = /^x(\d+)$/;

/** Reads one `X-Speakmux-Attempts` value. */
export function parseAttempts(value: string | null): { attempts: Attempt[]; more: number } {
  const attempts: Attempt[] = [];
  let more = 0;
  if (value === null || value.trim() === '') {
    return { attempts, more };
  }
  for (const raw of value.split(', ')) {
    const part = raw.trim();
    const moreMatch = MORE.exec(part);
    if (moreMatch) {
      more = Number(moreMatch[1]);
      continue;
    }
    const words = part.split(' ');
    let count = 1;
    const last = words[words.length - 1] ?? '';
    const countMatch = COUNT.exec(last);
    if (countMatch && words.length >= 3) {
      count = Number(countMatch[1]);
      words.pop();
    }
    const outcome = words.pop();
    if (outcome === undefined || words.length === 0) {
      continue;
    }
    attempts.push({ target: words.join(' '), outcome, count });
  }
  return { attempts, more };
}

/** Reads the routing headers of an answer. */
export function parseRouting(headers: Headers): Routing {
  const latency = headers.get('x-speakmux-latency-ms');
  const latencyMs = latency === null ? null : Number(latency);
  const ignored = headers.get('x-speakmux-ignored');
  return {
    provider: headers.get('x-speakmux-provider'),
    model: headers.get('x-speakmux-model'),
    latencyMs: latencyMs !== null && Number.isFinite(latencyMs) ? latencyMs : null,
    ...parseAttempts(headers.get('x-speakmux-attempts')),
    ignored:
      ignored === null
        ? []
        : ignored
            .split(',')
            .map((field) => field.trim())
            .filter(Boolean),
  };
}

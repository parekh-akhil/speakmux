/**
 * What a report is: its fields and the values they can have. `fields.json` has the lists; a test of the gateway
 * compares them with what it sends.
 */
import FIELDS from './fields.json' with { type: 'json' };

const DAY = 86_400_000;
const WEEK = 7 * DAY;

/**
 * `text` as a report, or null when it is not exactly one: a field more, a field less or a value that no gateway
 * sends. What is not on the list is never kept, not even as a mistake.
 */
export function reportOf(text, now) {
  let report;
  try {
    report = JSON.parse(text);
  } catch {
    return null;
  }
  if (report === null || typeof report !== 'object' || Array.isArray(report)) return null;
  const isStep = (value) => FIELDS.steps.includes(value);
  const isTruth = (value) => typeof value === 'boolean';
  const checks = {
    format: (value) => FIELDS.format.includes(value),
    week: (value) => weeksTaken(now).includes(value),
    once: (value) => typeof value === 'string' && /^[0-9a-f]{16}$/.test(value),
    version: (value) =>
      typeof value === 'string' &&
      /^\d{1,3}\.\d{1,3}\.\d{1,3}(-[a-z]{1,8}\.?\d{0,3})?$/.test(value),
    system: (value) => FIELDS.system.includes(value),
    processor: (value) => FIELDS.processor.includes(value),
    docker: isTruth,
    local_speech: isTruth,
    providers: (value) =>
      Array.isArray(value) &&
      new Set(value).size === value.length &&
      value.every((kind) => FIELDS.providers.includes(kind)),
    stt: isStep,
    tts: isStep,
    live: isStep,
  };
  const names = Object.keys(checks);
  if (Object.keys(report).length !== names.length) return null;
  return names.every((name) => Object.hasOwn(report, name) && checks[name](report[name]))
    ? report
    : null;
}

/**
 * The Mondays whose reports are taken at `now`: that of the week that ended last. For a gateway whose clock is up to a
 * day wrong it is two around a Monday.
 */
export function weeksTaken(now) {
  const last = (at) => {
    // The first day of 1970 was a Thursday, three days after a Monday.
    const monday = at - ((at + 3 * DAY) % WEEK);
    return new Date(monday - WEEK).toISOString().slice(0, 10);
  };
  return [...new Set([last(now - DAY), last(now + DAY)])];
}

/** The values `report` adds one to, each as `[field, value]`. */
export function valuesOf(report) {
  const single = ['version', 'system', 'processor', 'docker', 'local_speech', 'stt', 'tts', 'live'];
  return [
    ['reports', 'all'],
    ...single.map((field) => [field, String(report[field])]),
    ...report.providers.map((kind) => ['provider', kind]),
  ];
}

/**
 * Where the usage counts of speakmux arrive: `POST /v1/report`.
 *
 * Each report is added to the totals of its week and thrown away. What is kept is, for each week, how many reports
 * had each value of each field, each field on its own. So the totals cannot say which values came together in one
 * report. Its random number is kept until reports of its week are no longer taken, so that one that comes twice
 * counts once. The address a report comes from is only counted by Cloudflare's rate limit, for a minute. It is
 * never written down, here or in a log.
 *
 * docs/telemetry.md says all of this to who sends the reports. Change one with the other.
 */
import { reportOf, valuesOf, weeksTaken } from './report.js';

const PATH = '/v1/report';
const GUIDE = 'https://github.com/parekh-akhil/speakmux/blob/main/docs/telemetry.md';

/** The most bytes a report may have; a full one has about 400. */
const MOST_BYTES = 2_048;

/** The tables, made by the first report that finds none. */
const TABLES = [
  `CREATE TABLE IF NOT EXISTS totals (
     week TEXT NOT NULL, field TEXT NOT NULL, value TEXT NOT NULL, reports INTEGER NOT NULL,
     PRIMARY KEY (week, field, value)
   ) WITHOUT ROWID`,
  `CREATE TABLE IF NOT EXISTS counted (
     week TEXT NOT NULL, once TEXT NOT NULL, PRIMARY KEY (week, once)
   ) WITHOUT ROWID`,
];

export default {
  async fetch(request, env) {
    const { pathname } = new URL(request.url);
    if (pathname === '/' && request.method === 'GET') {
      return new Response(
        `Usage counts of speakmux gateways whose owners turned them on.\n${GUIDE}\n`,
      );
    }
    if (pathname !== PATH) return answer(404);
    if (request.method !== 'POST') return answer(405, { allow: 'POST' });
    const { success } = await env.FLOODS.limit({
      key: request.headers.get('cf-connecting-ip') ?? '',
    });
    if (!success) return answer(429, { 'retry-after': '60' });
    const report = reportOf(await textOf(request), Date.now());
    if (report === null) return answer(400);
    try {
      await count(env.COUNTS, report, Date.now());
    } catch {
      // The gateway tries again in some hours. What went wrong is not logged, because nothing here is.
      return answer(503);
    }
    return answer(204);
  },
};

/** An answer without a body. */
function answer(status, headers = {}) {
  return new Response(null, { status, headers });
}

/** The body of `request`, or null when it has more than a report can have. */
async function textOf(request) {
  if (request.body === null) return null;
  const decoder = new TextDecoder();
  let text = '';
  let bytes = 0;
  for await (const chunk of request.body) {
    bytes += chunk.byteLength;
    if (bytes > MOST_BYTES) return null;
    text += decoder.decode(chunk, { stream: true });
  }
  return text + decoder.decode();
}

/** Adds `report` to the totals of its week, all of it or nothing, unless it was counted before. */
async function count(database, report, now) {
  const add = database.prepare(
    `INSERT INTO totals (week, field, value, reports) VALUES (?1, ?2, ?3, 1)
     ON CONFLICT (week, field, value) DO UPDATE SET reports = reports + 1`,
  );
  const oldest = weeksTaken(now)[0];
  const statements = [
    // Fails when the report was counted, and the whole batch with it.
    database
      .prepare('INSERT INTO counted (week, once) VALUES (?1, ?2)')
      .bind(report.week, report.once),
    ...valuesOf(report).map(([field, value]) => add.bind(report.week, field, value)),
    database.prepare('DELETE FROM counted WHERE week < ?1').bind(oldest),
  ];
  try {
    await database.batch(statements);
  } catch (error) {
    const message = String(error);
    if (message.includes('UNIQUE constraint failed')) return;
    if (!message.includes('no such table')) throw error;
    await database.batch(TABLES.map((table) => database.prepare(table)));
    await database.batch(statements);
  }
}

/** The Worker as `wrangler.jsonc` describes it, run by Cloudflare's own runtime on this computer. */
import assert from 'node:assert/strict';
import { after, before, beforeEach, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { createTestHarness } from 'wrangler';
import FIELDS from '../src/fields.json' with { type: 'json' };
import { reportOf, weeksTaken } from '../src/report.js';

const ADDRESS = 'https://counts.speakmux.com/v1/report';
const server = createTestHarness({
  root: fileURLToPath(new URL('..', import.meta.url)),
  workers: [{ configPath: './wrangler.jsonc' }],
});
before(() => server.listen());
beforeEach(() => server.reset());
after(() => server.close());

const week = () => weeksTaken(Date.now())[0];
let last = 0;
/** A report that is taken, with `changes`. */
const report = (changes = {}) => ({
  format: 1,
  week: week(),
  once: (++last).toString(16).padStart(16, '0'),
  version: '0.2.0',
  system: 'linux',
  processor: 'x86_64',
  docker: true,
  local_speech: false,
  providers: ['deepgram', 'groq'],
  stt: '100-999',
  tts: '10-99',
  live: '0',
  ...changes,
});
/** Sends `body` from an address of its own, unless `from` names one. */
const send = (body, from = `203.0.113.${last % 250}`) =>
  server.fetch(ADDRESS, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'cf-connecting-ip': from },
    body: typeof body === 'string' ? body : JSON.stringify(body),
  });
const database = async () => (await server.getWorker().getEnv()).COUNTS;
/** The totals as `{ 'field=value': reports }`. */
const totals = async () => {
  const { results } = await (await database()).prepare('SELECT * FROM totals').all();
  return Object.fromEntries(results.map((row) => [`${row.field}=${row.value}`, row.reports]));
};

test('reports become totals of single fields, and one that comes twice counts once', async () => {
  const first = report();
  assert.equal((await send(first)).status, 204);
  assert.equal((await send(first)).status, 204);
  assert.equal(
    (await send(report({ system: 'macos', providers: ['groq'], docker: false }))).status,
    204,
  );

  assert.deepEqual(await totals(), {
    'reports=all': 2,
    'version=0.2.0': 2,
    'system=linux': 1,
    'system=macos': 1,
    'processor=x86_64': 2,
    'docker=true': 1,
    'docker=false': 1,
    'local_speech=false': 2,
    'provider=deepgram': 1,
    'provider=groq': 2,
    'stt=100-999': 2,
    'tts=10-99': 2,
    'live=0': 2,
  });
});

test('no address is kept, and a random number only while its week is taken', async () => {
  assert.equal((await send(report(), '198.51.100.77')).status, 204);
  const counts = await database();
  await counts.prepare("INSERT INTO counted VALUES ('2026-01-05', 'ffffffffffffffff')").run();
  assert.equal((await send(report(), '198.51.100.78')).status, 204);

  const { results: tables } = await counts
    .prepare(
      "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE '\\_%' ESCAPE '\\'",
    )
    .all();
  assert.deepEqual(tables.map((table) => table.name).sort(), ['counted', 'totals']);
  let everything = '';
  for (const table of ['counted', 'totals']) {
    everything += JSON.stringify((await counts.prepare(`SELECT * FROM ${table}`).all()).results);
  }
  assert.ok(!everything.includes('198.51.100'));
  assert.ok(!everything.includes('2026-01-05'));
  assert.deepEqual(server.getLogs(), []);
});

test('what is not exactly a report is refused and leaves nothing', async () => {
  const { live: _, ...short } = report();
  const refused = [
    '',
    'null',
    '[]',
    '{"format":',
    short,
    report({ name: 'zq-owner' }),
    report({ format: 2 }),
    report({ week: '2020-01-06' }),
    report({ once: 'zq' }),
    report({ version: '0.2.0; zq' }),
    report({ system: 'zq-os' }),
    report({ docker: 'yes' }),
    report({ providers: ['zq-my-entry'] }),
    report({ providers: ['groq', 'groq'] }),
    report({ providers: 'groq' }),
    report({ stt: '57' }),
    JSON.stringify(report()) + ' '.repeat(3_000),
  ];
  for (const [place, body] of refused.entries()) {
    assert.equal((await send(body, `192.0.2.${place}`)).status, 400, JSON.stringify(body));
  }
  assert.equal((await send(report())).status, 204);
  assert.equal((await totals())['reports=all'], 1);
});

test('one address cannot flood it, and others are still heard', async () => {
  const answers = [];
  for (let i = 0; i < 8; i += 1) answers.push((await send(report(), '192.0.2.200')).status);
  assert.deepEqual(answers.slice(0, 5), [204, 204, 204, 204, 204]);
  assert.ok(
    answers.slice(5).every((status) => status === 429),
    String(answers),
  );
  assert.equal((await send(report(), '192.0.2.201')).status, 204);
});

test('only a report has an address here', async () => {
  const get = (path, method = 'GET') => server.fetch(new URL(path, ADDRESS), { method });
  assert.equal((await get('/v1/report')).status, 405);
  assert.equal((await get('/v1/totals')).status, 404);
  const home = await get('/');
  assert.equal(home.status, 200);
  assert.match(await home.text(), /docs\/telemetry\.md/);
});

test('the week that ended is taken, and two around a Monday for clocks that are wrong', () => {
  const at = (time) => weeksTaken(Date.parse(time));
  assert.deepEqual(at('2027-01-14T12:00:00Z'), ['2027-01-04']);
  assert.deepEqual(at('2027-01-11T01:00:00Z'), ['2026-12-28', '2027-01-04']);
  assert.deepEqual(at('2027-01-17T23:00:00Z'), ['2027-01-04', '2027-01-11']);
});

test('every value on the lists is taken', () => {
  const now = Date.now();
  const lists = {
    system: FIELDS.system,
    processor: FIELDS.processor,
    stt: FIELDS.steps,
    format: FIELDS.format,
  };
  for (const [field, values] of Object.entries(lists)) {
    for (const value of values)
      assert.ok(reportOf(JSON.stringify(report({ [field]: value })), now));
  }
  assert.ok(
    reportOf(JSON.stringify(report({ providers: FIELDS.providers, version: '1.0.0-rc.1' })), now),
  );
  assert.ok(reportOf(JSON.stringify(report({ providers: [] })), now));
});

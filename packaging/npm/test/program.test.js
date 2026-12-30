import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { system } from '../lib/program.js';

const windows = process.platform === 'win32';
const tar = windows ? path.join(process.env.SystemRoot, 'System32', 'tar.exe') : 'tar';
const name = `speakmux-${system({ platform: process.platform, arch: process.arch, glibc: '2.35' })}`;
const archive = `${name}.${windows ? 'zip' : 'tar.gz'}`;

let work;
let server;
let asked = 0;

// A release whose program is Node under another name, so that a test can tell it what to do.
before(async () => {
  work = mkdtempSync(path.join(tmpdir(), 'speakmux-npm-'));
  mkdirSync(path.join(work, name));
  copyFileSync(process.execPath, path.join(work, name, windows ? 'speakmux.exe' : 'speakmux'));
  assert.equal(spawnSync(tar, [windows ? '-acf' : '-czf', archive, name], { cwd: work }).status, 0);
  const body = readFileSync(path.join(work, archive));

  const here = fileURLToPath(new URL('..', import.meta.url));
  for (const part of ['bin', 'lib', 'package.json']) cpSync(path.join(here, part), path.join(work, 'package', part), { recursive: true });
  const sum = createHash('sha256').update(body).digest('hex');
  writeFileSync(path.join(work, 'package', 'checksums.json'), JSON.stringify({ [archive]: sum }));

  server = createServer((request, answer) => {
    asked += 1;
    if (request.url === `/${archive}`) answer.end(body);
    else if (request.url === `/changed/${archive}`) answer.end('changed');
    else answer.writeHead(404).end();
  });
  await new Promise((ready) => server.listen(0, '127.0.0.1', ready));
});

after(() => {
  server.close();
  rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
});

const run = (home, args, folder = '') =>
  new Promise((done) => {
    const data = path.join(work, home);
    const child = spawn(process.execPath, [path.join(work, 'package/bin/speakmux.js'), ...args], {
      env: {
        ...process.env,
        LOCALAPPDATA: data,
        XDG_DATA_HOME: data,
        SPEAKMUX_LITE: '',
        SPEAKMUX_DOWNLOAD: `http://127.0.0.1:${server.address().port}${folder}`,
      },
    });
    let out = '';
    let error = '';
    child.stdout.on('data', (chunk) => (out += chunk));
    child.stderr.on('data', (chunk) => (error += chunk));
    child.on('close', (code) => done({ code, out, error }));
  });

const kept = (home) => {
  const [root] = existsSync(path.join(work, home)) ? readdirSync(path.join(work, home, 'speakmux-npm')) : [];
  return root ? readdirSync(path.join(work, home, 'speakmux-npm', root)) : [];
};

test('downloads once, passes the arguments on and ends as the program does', async () => {
  const script = 'console.log(process.argv.slice(1).join("|")); process.exit(7)';
  const first = await run('once', ['-e', script, '--', 'two words', '"quoted"']);
  assert.equal(first.out.trim(), 'two words|"quoted"');
  assert.equal(first.code, 7);
  assert.match(first.error, /Downloading speakmux/);
  const before = asked;
  const second = await run('once', ['-e', 'console.log("again")']);
  assert.deepEqual(second, { code: 0, out: 'again\n', error: '' });
  assert.equal(asked, before);
  assert.deepEqual(kept('once'), [name]);
});

test('refuses a file with another checksum and keeps nothing of it', async () => {
  const { code, out, error } = await run('changed', ['--version'], '/changed');
  assert.equal(code, 1);
  assert.equal(out, '');
  assert.match(error, /its checksum is another one/);
  assert.deepEqual(kept('changed'), []);
});

test('says when the release has no such file', async () => {
  const { code, error } = await run('missing', ['--version'], '/nothing');
  assert.equal(code, 1);
  assert.match(error, /the answer was 404/);
  assert.match(error, /speakmux\.com\/docs\/install/);
});

test('two first starts at the same time both work', async () => {
  const both = await Promise.all([1, 2].map(() => run('both', ['-e', 'console.log("hello")'])));
  for (const { code, out, error } of both) assert.deepEqual([code, out], [0, 'hello\n'], error);
  assert.deepEqual(kept('both'), [name]);
});

test('knows the systems of a release', () => {
  assert.equal(system({ platform: 'win32', arch: 'x64' }), 'windows-x64');
  assert.equal(system({ platform: 'win32', arch: 'arm64' }), 'windows-x64');
  assert.equal(system({ platform: 'darwin', arch: 'x64' }), 'macos-x64');
  assert.equal(system({ platform: 'darwin', arch: 'x64', appleProcessor: true }), 'macos-arm64');
  assert.equal(system({ platform: 'linux', arch: 'arm64', glibc: '2.35' }), 'linux-arm64');
  assert.throws(() => system({ platform: 'linux', arch: 'x64' }), /glibc/);
  assert.throws(() => system({ platform: 'freebsd', arch: 'x64' }), /no build/);
});

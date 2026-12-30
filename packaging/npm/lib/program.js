/*
 * Finds the program of this version, and downloads it from the page of the release the first time.
 *
 * It is kept in a folder of the user and not in npm's: `speakmux start` and `speakmux autostart` start it again from
 * where it is, and npm empties the folder of `npx` at any time. The checksums come with this package.
 */
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createWriteStream, existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { Readable, Transform } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { setTimeout as wait } from 'node:timers/promises';

const read = (file) => JSON.parse(readFileSync(new URL(`../${file}`, import.meta.url), 'utf8'));

/** The name of a system in the names of the files. */
export function system({ platform, arch, glibc, appleProcessor }) {
  if (platform === 'win32' && (arch === 'x64' || arch === 'arm64')) return 'windows-x64';
  // Node for Intel, on an Apple processor, says x64.
  if (platform === 'darwin' && (arch === 'arm64' || appleProcessor)) return 'macos-arm64';
  if (platform === 'darwin' && arch === 'x64') return 'macos-x64';
  if (platform === 'linux' && (arch === 'x64' || arch === 'arm64')) {
    if (!glibc) throw new Error('it needs glibc, which this system does not have. Its Docker image runs here');
    return `linux-${arch}`;
  }
  throw new Error(`there is no build for ${platform} on ${arch}`);
}

const thisSystem = () =>
  system({
    platform: process.platform,
    arch: process.arch,
    glibc: process.platform === 'linux' && process.report.getReport().header.glibcVersionRuntime,
    appleProcessor:
      process.platform === 'darwin' &&
      spawnSync('sysctl', ['-n', 'hw.optional.arm64'], { encoding: 'utf8' }).stdout?.trim() === '1',
  });

const dataFolder = (env) =>
  process.platform === 'win32'
    ? (env.LOCALAPPDATA ?? path.join(homedir(), 'AppData', 'Local'))
    : env.XDG_DATA_HOME || path.join(homedir(), '.local', 'share');

async function download(url, file) {
  const answer = await fetch(url).catch((error) => {
    throw new Error(`${url} could not be downloaded: ${error.cause?.message ?? error.message}`);
  });
  if (!answer.ok) throw new Error(`${url} could not be downloaded: the answer was ${answer.status}`);
  const hash = createHash('sha256');
  const hashed = new Transform({
    transform(chunk, _, done) {
      hash.update(chunk);
      done(null, chunk);
    },
  });
  await pipeline(Readable.fromWeb(answer.body), hashed, createWriteStream(file));
  return hash.digest('hex');
}

function unpack(archive, folder) {
  // The tar of Windows reads zip files. Another one may come first in the Path, and may not.
  const tar = process.platform === 'win32' ? path.join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'tar.exe') : 'tar';
  const { status, error, stderr } = spawnSync(tar, ['-xf', archive, '-C', folder], { encoding: 'utf8' });
  if (status !== 0) throw new Error(`the download could not be unpacked: ${error?.message ?? stderr.trim()}`);
}

// Windows refuses to move a new program while its virus scanner reads it, which takes a moment.
async function move(from, to, there) {
  for (let left = 20; ; left -= 1) {
    try {
      return renameSync(from, to);
    } catch (error) {
      if (existsSync(there)) return; // another start of speakmux was faster
      if (left === 0 || !['EPERM', 'EACCES', 'EBUSY'].includes(error.code)) throw error;
      await wait(250);
    }
  }
}

/** The path of the program. */
export async function program({ env = process.env, version = read('package.json').version, checksums } = {}) {
  const name = `${env.SPEAKMUX_LITE === '1' ? 'speakmux-lite' : 'speakmux'}-${thisSystem()}`;
  const root = path.join(dataFolder(env), 'speakmux-npm', version);
  const file = path.join(root, name, process.platform === 'win32' ? 'speakmux.exe' : 'speakmux');
  if (existsSync(file)) return file;

  const archive = `${name}.${process.platform === 'win32' ? 'zip' : 'tar.gz'}`;
  const expected = (checksums ?? read('checksums.json'))[archive];
  if (!expected) throw new Error(`this package has no checksum for ${archive}`);
  const from = env.SPEAKMUX_DOWNLOAD || `https://github.com/parekh-akhil/speakmux/releases/download/v${version}`;

  mkdirSync(root, { recursive: true });
  const work = mkdtempSync(path.join(root, '.new-'));
  try {
    // Not on the standard output, which may be read by another program.
    console.error(`Downloading speakmux ${version}, once`);
    if ((await download(`${from}/${archive}`, path.join(work, archive))) !== expected) {
      throw new Error('the download is not the file of the release: its checksum is another one');
    }
    unpack(path.join(work, archive), work);
    await move(path.join(work, name), path.join(root, name), file);
  } finally {
    rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
  return file;
}

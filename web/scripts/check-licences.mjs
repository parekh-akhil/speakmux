/**
 * Checks the licence of every npm package the built page ships: those with
 * a module in the build, not the tools that make it.
 * Each must be one that deny.toml allows for the crates, with one more for
 * the fonts, which are files of their own and keep their licence. A licence
 * written as an expression passes when one side of an OR passes and both
 * sides of an AND do.
 *
 * Usage: npm run build, then npm run licences. Exits with 1
 * and lists each package that fails.
 */
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

/** Licences allowed besides those of deny.toml, each for one kind of package. */
const EXTRA = [{ licence: 'OFL-1.1', applies: (name) => name.startsWith('@fontsource') }];

/** The `allow` list of `[licenses]` in deny.toml. */
function allowed() {
  const text = readFileSync(new URL('../../deny.toml', import.meta.url), 'utf8');
  const section = text.split(/^\[licenses\]$/m)[1]?.split(/^\[/m)[0] ?? '';
  const list = section.match(/^allow\s*=\s*\[([^\]]*)\]/m)?.[1] ?? '';
  return new Set([...list.matchAll(/"([^"]+)"/g)].map((match) => match[1]));
}

/**
 * Every package the page ships, by name and version, with its folder: the
 * list the build writes (vite.config.ts), of the packages that have a module
 * in the built page.
 */
function shipped() {
  const list = new URL('../node_modules/.speakmux/shipped.json', import.meta.url);
  if (!existsSync(list)) {
    console.error('No list of shipped packages: run `npm run build` first.');
    process.exit(1);
  }
  const folders = JSON.parse(readFileSync(list, 'utf8'));
  return folders.map((path) => {
    const manifest = JSON.parse(readFileSync(join(path, 'package.json'), 'utf8'));
    return { id: `${manifest.name}@${manifest.version}`, name: manifest.name, path };
  });
}

/** The licence a package.json declares, as an SPDX expression. */
function licenceOf(path) {
  const manifest = JSON.parse(readFileSync(join(path, 'package.json'), 'utf8'));
  if (typeof manifest.license === 'string') return manifest.license;
  if (manifest.license?.type) return manifest.license.type;
  if (Array.isArray(manifest.licenses)) {
    return manifest.licenses.map((licence) => licence.type ?? licence).join(' OR ');
  }
  return null;
}

/** Whether `expression` passes when each single licence passes `ok`. */
function passes(expression, ok) {
  const tokens = expression.replace(/[()]/g, (bracket) => ` ${bracket} `).split(/\s+/);
  const words = tokens.filter((token) => token !== '');
  let at = 0;
  const either = () => {
    let result = both();
    while (words[at] === 'OR') {
      at += 1;
      result = both() || result;
    }
    return result;
  };
  const both = () => {
    let result = one();
    while (words[at] === 'AND') {
      at += 1;
      result = one() && result;
    }
    return result;
  };
  const one = () => {
    const word = words[at++];
    if (word === '(') {
      const inner = either();
      at += 1;
      return inner;
    }
    return ok(word.replace(/\+$/, ''));
  };
  const result = either();
  return result && at === words.length;
}

const allow = allowed();
const failures = [];
const packages = shipped();
for (const { id, name, path } of packages) {
  const licence = licenceOf(path);
  const ok = (single) =>
    allow.has(single) || EXTRA.some((extra) => extra.licence === single && extra.applies(name));
  if (licence === null || !passes(licence, ok)) failures.push(`${id}: ${licence ?? 'no licence'}`);
}
if (failures.length > 0) {
  console.error(`Packages whose licence is not allowed (${failures.length}):`);
  for (const failure of failures) console.error(`  ${failure}`);
  process.exit(1);
}
console.log(`${packages.length} packages shipped, each with a licence that is allowed.`);

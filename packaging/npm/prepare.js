// Before `npm publish`: takes the checksums of the published release into the package, and stops without one.
import { copyFileSync, readFileSync, writeFileSync } from 'node:fs';

const here = (file) => new URL(file, import.meta.url);
const { version } = JSON.parse(readFileSync(here('package.json'), 'utf8'));
const cargo = readFileSync(here('../../Cargo.toml'), 'utf8').match(/^\[workspace\.package\][^[]*?^version = "(.*)"/m)?.[1];
if (cargo !== version) throw new Error(`package.json has version ${version}, and Cargo.toml ${cargo}`);

const url = `https://github.com/parekh-akhil/speakmux/releases/download/v${version}/SHA256SUMS`;
const answer = await fetch(url);
if (!answer.ok) throw new Error(`${url}: ${answer.status}. Publish the release on GitHub first`);
const lines = (await answer.text()).trim().split('\n');
const sums = Object.fromEntries(lines.map((line) => line.trim().split(/\s+\*?/).reverse()));
if (Object.keys(sums).length !== 10 || !Object.values(sums).every((sum) => /^[0-9a-f]{64}$/.test(sum))) {
  throw new Error(`${url} does not have the ten files of a release`);
}
writeFileSync(here('checksums.json'), `${JSON.stringify(sums, null, 2)}\n`);
copyFileSync(here('../../LICENSE'), here('LICENSE'));
console.log(`The checksums of speakmux ${version} are in checksums.json`);

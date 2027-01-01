/*
 * Makes the picture of a shared link for each post that has none: its colour, heading and cover, 1200 by 630.
 * It needs a browser, so the build does not do it. The browser is the one of the tests in web/:
 *
 *   npm run build && node share.mjs            all that are missing
 *   npm run build && node share.mjs <post>     one, by the name of its file, after its heading changed
 *
 * CHROMIUM names another browser to use.
 */
import { createRequire } from 'node:module';
import { existsSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { readPosts } from './blog.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const { chromium } = createRequire(path.join(here, '../web/package.json'))('@playwright/test');
const only = process.argv[2];
const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM,
  args: ['--allow-file-access-from-files'],
});
const page = await browser.newPage({ viewport: { width: 1200, height: 630 }, colorScheme: 'light' });
for (const { slug } of readPosts(here, [])) {
  const picture = path.join(here, 'blog-page/share', `${slug}.png`);
  if (only ? slug !== only : existsSync(picture)) continue;
  await page.goto(pathToFileURL(path.join(here, 'dist/blog', `${slug}.html`)).href);
  await page.addStyleTag({
    content: `.opens{position:fixed;inset:0;z-index:9;display:grid;align-items:center;padding:0 64px}
      .opens:not(.list) .wrap{width:100%;grid-template-columns:1fr 520px;gap:48px}
      .opens h1{font-size:58px}.opens :is(.lead,.back,.when){display:none}.opens h1::before{content:'speakmux';display:block;font-size:30px;letter-spacing:-.01em;margin-bottom:22px}`,
  });
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: picture });
  console.log(picture);
}
await browser.close();

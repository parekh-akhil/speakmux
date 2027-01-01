/*
 * Builds the site into dist/: the landing page as it is, the docs from the Markdown of the repository, and the blog
 * from blog/.
 *
 *   npm run build           for a look at it here
 *   npm run build:online    for https://speakmux.com/: also what needs the full address, and links without .html
 *
 * It stops at a link, an anchor or a picture that leads nowhere, and at a guide the menu does not know.
 * REPO_ROOT reads the Markdown from another checkout.
 * GOOGLE_ANALYTICS_ID, such as G-ABC123, adds Google Analytics to the online build: the question to the visitor, its
 * part of the privacy page and what the browser may load. It is a setting of the host and not in the repository, so
 * that a copy of the site does not count for ours.
 */
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Marked } from 'marked';
import { blogPages, cards, feed, readPosts } from './blog.mjs';
import { HIDDEN, MENU } from './docs-menu.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(process.env.REPO_ROOT ?? path.join(HERE, '..'));
const OUT = path.join(HERE, 'dist');
const GITHUB = 'https://github.com/parekh-akhil/speakmux';
const SITE_URL = process.argv[2]?.replace(/\/*$/, '/');
// The host serves docs/install.html as docs/install, and docs/index.html as docs/.
const clean = (to) => to.replace(/(^|\/)index\.html(?=#|$)/, '$1').replace(/\.html(?=#|$)/, '');

const ANALYTICS = SITE_URL ? (process.env.GOOGLE_ANALYTICS_ID ?? '').trim() : '';

const problems = [];
if (ANALYTICS && !/^G-[A-Z0-9]+$/.test(ANALYTICS)) {
  problems.push('GOOGLE_ANALYTICS_ID is not a measurement ID: it starts with G- and has capital letters and digits');
}
// The script that asks. It is empty without an ID.
const analytics = (up) =>
  ANALYTICS
    ? `\n  <script src="${up}analytics.js" data-id="${escape(ANALYTICS)}" data-privacy="${up}privacy"></script>`
    : '';
const privacy = (up) => `<a href="${up}privacy.html">Privacy</a>`;
const escape = (text) => text.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const plain = (html) =>
  html
    .replace(/<[^>]+>/g, '')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, '&');

// GitHub's way to make an anchor of a heading, so one link works in both places.
const slugger = () => {
  const seen = new Map();
  return (text) => {
    const slug = text
      .trim()
      .toLowerCase()
      .replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, '')
      .replace(/ /g, '-');
    const count = seen.get(slug) ?? 0;
    seen.set(slug, count + 1);
    return count ? `${slug}-${count}` : slug;
  };
};

const pages = MENU.flatMap((group) => group.pages.map((page) => ({ ...page, group: group.title })));
for (const page of pages) {
  // docs/providers/groq.md becomes docs/providers/groq.html, and KNOWN_ISSUES.md docs/known-issues.html.
  page.out ??= page.file.startsWith('docs/')
    ? page.file.replace(/\.md$/, '.html')
    : `docs/${page.file.toLowerCase().replaceAll('_', '-').replace(/\.md$/, '.html')}`;
}
const posts = readPosts(HERE, problems);
const byFile = new Map([...pages, ...posts].map((page) => [page.file, page]));

const markdown = (dir) =>
  readdirSync(path.join(ROOT, dir), { withFileTypes: true }).flatMap((entry) => {
    const file = `${dir}/${entry.name}`;
    if (entry.isDirectory()) return markdown(file);
    return entry.name.endsWith('.md') ? [file] : [];
  });
for (const file of markdown('docs')) {
  if (!byFile.has(file) && !HIDDEN.some((pattern) => pattern.test(file))) {
    problems.push(`${file} is neither in the menu nor hidden: see docs-menu.mjs`);
  }
}

const pictures = new Set();
const links = []; // { from, to, anchor }, looked up when every page is read

function read(page) {
  const slug = slugger();
  const relative = (to) => path.posix.relative(path.posix.dirname(page.out), to);
  page.headings = [];

  // The path of a link in the repository, and the part after its #.
  const resolve = (href) => {
    const [file, anchor] = href.split('#');
    return [file ? path.posix.join(path.posix.dirname(page.file), file) : page.file, anchor];
  };

  const marked = new Marked({
    gfm: true,
    renderer: {
      heading({ tokens, depth }) {
        const html = this.parser.parseInline(tokens);
        const text = plain(html);
        const id = slug(text);
        page.headings.push({ id, depth, text, html: html.replace(/<\/?a[^>]*>/g, '') });
        if (depth === 1) return `<h1 id="${id}">${html}</h1>\n`;
        return `<h${depth} id="${id}">${html} <a class="anchor" href="#${id}" aria-label="Link to this part">#</a></h${depth}>\n`;
      },
      link({ href, tokens }) {
        let text = this.parser.parseInline(tokens);
        if (/^(https?|mailto):/.test(href)) return `<a href="${escape(href)}">${text}</a>`;
        const [file, anchor] = resolve(href);
        const target = byFile.get(file);
        const hash = anchor ? `#${anchor}` : '';
        if (target) {
          links.push({ from: page.file, to: target, anchor });
          // "See routing.md" is for readers of the repository. Here the guide has a name.
          if (/^[\w./-]+\.md$/.test(text)) text = target.name ?? target.title;
          return `<a href="${target === page ? hash || '#' : relative(target.out) + hash}">${text}</a>`;
        }
        if (!existsSync(path.join(ROOT, file))) problems.push(`${page.file}: no such file: ${href}`);
        return `<a href="${GITHUB}/blob/main/${file}${hash}">${text}</a>`;
      },
      image({ href, text }) {
        if (/^https?:/.test(href)) return '';
        const [file] = resolve(href);
        if (!existsSync(path.join(ROOT, file))) problems.push(`${page.file}: no such picture: ${href}`);
        pictures.add(file);
        const picture = relative(`docs/pictures/${path.posix.basename(file)}`);
        return `<img src="${picture}" alt="${escape(text)}" loading="lazy">`;
      },
    },
  });
  page.html = marked
    .parse(
      readFileSync(path.join(ROOT, page.file), 'utf8')
        .replace(/^---\n[\s\S]*?\n---\n/, '') // what a skill says about itself, for agents
        .replace(/<!--[\s\S]*?-->/g, ''),
    )
    .replaceAll('<table>', '<div class="scroll" tabindex="0"><table>')
    .replaceAll('</table>', '</table></div>');
  if (page.note) page.html = page.html.replace('</h1>', `</h1>\n<p class="note">${page.note}</p>`);
  page.description ??= plain(page.html.match(/<p>([\s\S]*?)<\/p>/)?.[1] ?? page.about)
    .replace(/\s+/g, ' ')
    .slice(0, 300)
    .replace(/(.{60,155}[.:]) .*/, '$1');
}
[...pages, ...posts].forEach(read);

for (const { from, to, anchor } of links) {
  if (anchor && !to.headings.some((heading) => heading.id === anchor)) {
    problems.push(`${from}: ${to.file} has no heading for #${anchor}`);
  }
}

const template = readFileSync(path.join(HERE, 'docs-page/page.html'), 'utf8');
const blogTemplate = readFileSync(path.join(HERE, 'blog-page/page.html'), 'utf8');
const menu = (current, up) =>
  MENU.map(
    (group) => `<h2>${group.title}</h2>
<ul>
${group.pages
  .map(({ file, title }) => {
    const page = byFile.get(file);
    return `<li><a href="${up}${page.out}"${page === current ? ' aria-current="page"' : ''}>${title}</a></li>`;
  })
  .join('\n')}
</ul>`,
  ).join('\n');

function write(out, values, from = template) {
  const up = '../'.repeat(out.split('/').length - 1);
  const head = SITE_URL ? `<link rel="canonical" href="${SITE_URL}${clean(out)}">` : '';
  const html = from.replace(/\{\{(\w+)\}\}/g, (_, name) => ({ up, head, analytics: analytics(up), ...values })[name] ?? '');
  mkdirSync(path.dirname(path.join(OUT, out)), { recursive: true });
  writeFileSync(path.join(OUT, out), html);
}

rmSync(OUT, { recursive: true, force: true });
const files = ['index.html', 'site.css', 'site.js', 'talk.js', 'llms.txt', 'favicon.ico', 'audio', 'fonts', 'img'];
if (ANALYTICS) files.push('analytics.js');
for (const part of files) {
  cpSync(path.join(HERE, part), path.join(OUT, part), { recursive: true });
}
// The prompt for an AI agent, and the release it names, are written in docs/agents.md only.
const prompt = readFileSync(path.join(ROOT, 'docs/agents.md'), 'utf8').match(/```text\n([\s\S]*?)\n```/)?.[1] ?? '';
const tag = prompt.match(/speakmux\/(v[\d.]+)\//)?.[1];
if (!tag) problems.push('docs/agents.md: no prompt that names a release');
const filled = (file, values) =>
  writeFileSync(
    path.join(OUT, file),
    readFileSync(path.join(OUT, file), 'utf8').replace(/\{\{([\w-]+)\}\}/g, (_, name) => values[name]),
  );
filled('index.html', {
  version: tag?.slice(1),
  prompt: escape(prompt).replaceAll('\n', '&#10;'),
  'prompt-to-read': prompt
    .split('\n\n')
    .map((part) => `<p>${escape(part)}</p>`)
    .join(''),
  privacy: `\n        ${privacy('')}`,
  posts: cards(posts.slice(0, 3), ''),
  analytics: analytics(''),
});
filled('llms.txt', {
  tag,
  posts: posts
    .map((post) => `- [${post.headings[0].text}](https://speakmux.com/${clean(post.out)}): ${post.description}`)
    .join('\n'),
});
for (const part of ['docs.css', 'docs.js']) {
  mkdirSync(path.join(OUT, 'docs'), { recursive: true });
  cpSync(path.join(HERE, 'docs-page', part), path.join(OUT, 'docs', part));
}
for (const picture of pictures) {
  cpSync(path.join(ROOT, picture), path.join(OUT, 'docs/pictures', path.basename(picture)));
}

pages.forEach((page, i) => {
  const up = '../'.repeat(page.out.split('/').length - 1);
  const parts = page.headings.filter(({ depth }) => depth === 2 || depth === 3);
  const step = (other, label) =>
    other ? `<a href="${up}${other.out}"><small>${label}</small>${other.title}</a>` : '<span></span>';
  write(page.out, {
    title: `${page.title}: speakmux docs`,
    description: escape(page.description),
    menu: menu(page, up),
    body: page.html,
    parts: parts.length
      ? `<nav class="parts" aria-label="On this page"><h2>On this page</h2><ul>${parts
          .map(({ id, depth, html }) => `<li class="d${depth}"><a href="#${id}">${html}</a></li>`)
          .join('')}</ul></nav>`
      : '',
    foot: `<p class="edit"><a href="${GITHUB}/edit/main/${page.file}">Improve this page on GitHub</a> ${privacy(up)}</p>
<nav class="steps" aria-label="Next pages">${step(pages[i - 1], 'Before')}${step(pages[i + 1], 'Next')}</nav>`,
  });
});

write('docs/index.html', {
  title: 'speakmux docs',
  description: 'How to install speakmux, add speech services, set up routes and call the API.',
  menu: menu(null, '../'),
  body: readFileSync(path.join(HERE, 'docs-page/start.html'), 'utf8').replace(
    '{{groups}}',
    MENU.map(
      (group) =>
        `<section><h2>${group.title}</h2><ul>${group.pages
          .map(({ file, title, about }) => {
            const page = byFile.get(file);
            return `<li><a href="../${page.out}">${title}</a> <span>${about}</span></li>`;
          })
          .join('')}</ul></section>`,
    ).join('\n'),
  ),
});

write('privacy.html', {
  title: 'Privacy on this website: speakmux',
  description: 'What speakmux.com counts about visits, what it does not, and who handles it.',
  menu: menu(null, ''),
  body: readFileSync(path.join(HERE, 'docs-page/privacy.html'), 'utf8').replace('{{google}}\n', () =>
    ANALYTICS ? readFileSync(path.join(HERE, 'docs-page/privacy-google.html'), 'utf8') : '',
  ),
});

const blog = blogPages(posts, { here: HERE, site: SITE_URL, escape, prompt });
for (const { out, values } of blog) write(out, values, blogTemplate);
for (const { slug, file } of posts) {
  if (SITE_URL && !existsSync(path.join(HERE, 'blog-page/share', `${slug}.png`))) {
    problems.push(`${file}: no picture for shared links: see share.mjs`);
  }
}
for (const part of ['blog.css', 'blog.js']) cpSync(path.join(HERE, 'blog-page', part), path.join(OUT, 'blog', part));
cpSync(path.join(HERE, 'blog-page/share'), path.join(OUT, 'blog/share'), { recursive: true });
writeFileSync(path.join(OUT, 'blog/feed.xml'), feed(posts, SITE_URL ?? 'https://speakmux.com/', escape));

// What the search looks through: the text of every part of every page.
const index = pages.flatMap((page) => {
  const parts = page.html.split(/(?=<h[1-6] id=")/);
  return parts.flatMap((part) => {
    const id = part.match(/^<h[1-6] id="([^"]*)"/)?.[1];
    if (id === undefined) return [];
    const heading = page.headings.find((h) => h.id === id);
    const text = plain(part.replace(/^<h\d[\s\S]*?<\/h\d>/, '').replace(/<\/(p|li|td|th|pre)>/g, ' '));
    return [
      [
        page.out.replace(/^docs\//, '') + (heading.depth === 1 ? '' : `#${id}`),
        page.title,
        heading.text,
        text.replace(/\s+/g, ' ').trim(),
      ],
    ];
  });
});
writeFileSync(path.join(OUT, 'docs/search-index.js'), `window.speakmuxDocs=${JSON.stringify(index)};\n`);

// The links of the landing page, of the start page of the docs and of the blog.
for (const file of ['index.html', 'docs/index.html', ...blog.map(({ out }) => out)]) {
  const html = readFileSync(path.join(OUT, file), 'utf8');
  for (const [, href] of html.matchAll(/(?:href|src|srcset)="([^"]+)"/g)) {
    if (/^(https?:|#)/.test(href)) continue;
    const [to, anchor] = href.split('#');
    const target = path.join(OUT, path.dirname(file), to);
    if (!existsSync(target)) problems.push(`${file}: no such file: ${href}`);
    else if (anchor && !readFileSync(target, 'utf8').includes(`id="${anchor}"`))
      problems.push(`${file}: no such part: ${href}`);
  }
}

if (SITE_URL) {
  const landing = path.join(OUT, 'index.html');
  writeFileSync(
    landing,
    readFileSync(landing, 'utf8')
      .replace('content="img/share.png"', `content="${SITE_URL}img/share.png"`)
      .replace('</head>', `  <link rel="canonical" href="${SITE_URL}">\n  <meta property="og:url" content="${SITE_URL}">\n</head>`),
  );
  const dates = new Map(posts.map((post) => [clean(post.out), post.updated ?? post.date]));
  const all = ['', 'docs/', ...pages.map((page) => clean(page.out)), 'blog/', ...dates.keys(), 'privacy'];
  writeFileSync(
    path.join(OUT, 'sitemap.xml'),
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${all
      .map((page) => `<url><loc>${SITE_URL}${page}</loc>${dates.has(page) ? `<lastmod>${dates.get(page)}</lastmod>` : ''}</url>`)
      .join('\n')}\n</urlset>\n`,
  );
  writeFileSync(path.join(OUT, 'robots.txt'), `User-agent: *\nAllow: /\nSitemap: ${SITE_URL}sitemap.xml\n`);
}

if (SITE_URL) {
  // For an address that leads nowhere, at any depth: so its own links start at the root.
  const notFound = template.replace(/\{\{(\w+)\}\}/g, (_, name) => {
    const values = {
      up: '/',
      analytics: analytics('/'),
      head: '<meta name="robots" content="noindex">',
      title: 'Page not found: speakmux',
      description: 'This page does not exist.',
      menu: menu(null, '/'),
      body: readFileSync(path.join(HERE, 'docs-page/not-found.html'), 'utf8'),
    };
    return values[name] ?? '';
  });
  writeFileSync(path.join(OUT, '404.html'), notFound);
  let headers = readFileSync(path.join(HERE, '_headers'), 'utf8');
  if (ANALYTICS) {
    // What Google lists for Analytics without its advertising features:
    // https://developers.google.com/tag-platform/security/guides/csp
    const tags = 'https://www.googletagmanager.com';
    const change = (from, to) => {
      if (!headers.includes(from)) problems.push(`_headers: no "${from}" to widen for Google Analytics`);
      headers = headers.replace(from, to);
    };
    change('Cloudflare Web Analytics only.', 'Cloudflare Web Analytics and Google Analytics only.');
    change(
      "script-src 'self'",
      `connect-src 'self' ${tags} https://*.google-analytics.com https://*.google.com; script-src 'self' ${tags}`,
    );
    change("img-src 'self' data:", `img-src 'self' data: ${tags} https://*.google-analytics.com`);
  }
  writeFileSync(path.join(OUT, '_headers'), headers);

  const written = ['index.html', 'docs/index.html', '404.html', 'privacy.html', ...pages.map((page) => page.out), ...blog.map(({ out }) => out)];
  for (const file of written) {
    const html = readFileSync(path.join(OUT, file), 'utf8');
    writeFileSync(
      path.join(OUT, file),
      html.replace(/ href="(?!https?:|mailto:|#)([^"]+)"/g, (_, href) => ` href="${clean(href) || './'}"`),
    );
  }
  writeFileSync(
    path.join(OUT, 'docs/search-index.js'),
    `window.speakmuxDocs=${JSON.stringify(index.map(([to, ...rest]) => [clean(to), ...rest]))};\n`,
  );
}

if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}
console.log(`${pages.length} guides, ${index.length} parts to search, ${links.length} links between guides`);

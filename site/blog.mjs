/*
 * The blog: its Markdown is in blog/, its look in blog-page/, and its pictures in blog-covers.mjs.
 *
 * A post starts with a few lines about itself:
 *
 *   title        for the browser and for search, at most 60 characters. The heading of the page is the # line
 *   description  for search, at most 155 characters
 *   date         when it was published, and `updated` when its facts were checked again
 *   tried        what its steps were run with
 *   cover        a name of blog-covers.mjs
 *   next         two other posts to read, by the names of their files
 *
 * The first paragraph is shown large, beside the picture. {{prompt}} stands for the prompt of docs/agents.md, and
 * {{talk.py}} for that file in blog/, so that the program people copy is the one that was run.
 */
import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { COVERS } from './blog-covers.mjs';

const day = (date) => new Date(`${date}T00:00:00Z`).toLocaleDateString('en-US', { dateStyle: 'long', timeZone: 'UTC' });

export function readPosts(here, problems) {
  const posts = readdirSync(path.join(here, 'blog'))
    .filter((name) => name.endsWith('.md'))
    .map((name) => {
      const head = readFileSync(path.join(here, 'blog', name), 'utf8').match(/^---\n([\s\S]*?)\n---\n/)?.[1] ?? '';
      const post = Object.fromEntries(head.split('\n').map((line) => line.split(/: (.*)/s).slice(0, 2)));
      const wrong = (what) => problems.push(`site/blog/${name}: ${what}`);
      for (const field of ['title', 'description', 'date', 'tried', 'cover', 'next']) {
        if (!post[field]) wrong(`no ${field}`);
      }
      if (post.title?.length > 60) wrong(`the title has ${post.title.length} characters, and search shows about 60`);
      if (post.description?.length > 155) wrong(`the description has ${post.description.length} characters of 155`);
      if (!COVERS[post.cover]) wrong(`no such cover: ${post.cover}`);
      return {
        ...post,
        slug: name.slice(0, -3),
        file: `site/blog/${name}`,
        out: `blog/${name.replace(/md$/, 'html')}`,
      };
    })
    // The newest first. Posts of one day follow their `order`.
    .sort((a, b) => b.date.localeCompare(a.date) || Number(a.order ?? 9) - Number(b.order ?? 9));
  for (const post of posts) {
    post.more = (post.next ?? '').split(', ').map((slug) => posts.find((other) => other.slug === slug));
    if (post.more.includes(undefined)) problems.push(`${post.file}: \`next\` names a post that is not there`);
  }
  return posts;
}

// After build.mjs has made HTML of them: takes the heading and the first paragraph out of the text.
const split = (post) => {
  const [, heading, lead, body] = post.html.match(/^\s*<h1[^>]*>([\s\S]*?)<\/h1>\s*<p>([\s\S]*?)<\/p>([\s\S]*)$/) ?? [];
  // A name such as speech-to-text stays on one line of a heading.
  return { heading: heading?.replace(/speech-to-text|text-to-speech/gi, '<span class="whole">$&</span>'), lead, body };
};

const cover = ({ cover: name }) => COVERS[name];
const card = (post, up, level = 'h3') => `<li class="card">
  <a href="${up}${post.out}">
    <div class="cover ${cover(post).ground}">${cover(post).art}</div>
    <${level}>${split(post).heading}</${level}>
  </a>
  <p>${post.description}</p>
</li>`;

export const cards = (posts, up) => posts.map((post) => card(post, up)).join('\n');

export function blogPages(posts, { here, site, escape, prompt }) {
  const json = (data) => `<script type="application/ld+json">${JSON.stringify(data).replace(/</g, '\\u003c')}</script>`;
  const maker = { '@type': 'Organization', name: 'speakmux', url: 'https://speakmux.com/' };
  const shared = (post, out) =>
    `<meta property="og:type" content="${post ? 'article' : 'website'}">
  <meta property="og:site_name" content="speakmux">
  <meta property="og:title" content="${escape(post ? post.title : 'The speakmux blog')}">
  <meta property="og:description" content="${escape(post ? post.description : ABOUT)}">
  <meta property="og:image" content="${site ?? ''}${post ? `blog/share/${post.slug}.png` : 'img/share.png'}">
  <meta property="og:image:width" content="1200">
  <meta property="og:image:height" content="630">
  <meta name="twitter:card" content="summary_large_image">
  <link rel="alternate" type="application/rss+xml" title="The speakmux blog" href="${site ? `${site}blog/` : ''}feed.xml">${
    site ? `\n  <meta property="og:url" content="${site}${out}">\n  <link rel="canonical" href="${site}${out}">` : ''
  }`;

  const pages = posts.map((post) => {
    const { heading, lead, body } = split(post);
    const out = post.out.replace('.html', '');
    const parts = post.headings.filter(({ depth }) => depth === 2);
    return {
      out: post.out,
      values: {
        title: escape(post.title),
        description: escape(post.description),
        shared: `${shared(post, out)}
  ${json({
    '@context': 'https://schema.org',
    '@graph': [
      {
        '@type': 'BlogPosting',
        headline: post.headings[0].text,
        description: post.description,
        image: `https://speakmux.com/blog/share/${post.slug}.png`,
        datePublished: post.date,
        dateModified: post.updated ?? post.date,
        author: maker,
        publisher: maker,
        mainEntityOfPage: `https://speakmux.com/${out}`,
      },
      {
        '@type': 'BreadcrumbList',
        itemListElement: [
          { '@type': 'ListItem', position: 1, name: 'Blog', item: 'https://speakmux.com/blog/' },
          { '@type': 'ListItem', position: 2, name: post.headings[0].text },
        ],
      },
    ],
  })}`,
        body: `<article>
  <header class="band opens ${cover(post).ground}">
    <div class="wrap">
      <div>
        <p class="back"><a href="index.html">Blog</a></p>
        <h1>${heading}</h1>
        <p class="lead">${lead}</p>
        <p class="when"><time datetime="${post.date}">${day(post.date)}</time>${
          post.updated ? `, checked again on ${day(post.updated)}` : ''
        }. ${escape(post.tried)}</p>
      </div>
      ${cover(post).art}
    </div>
  </header>
  <div class="reads">
    <nav class="parts" aria-label="On this page"><h2>On this page</h2><ul>${parts
      .map(({ id, html }) => `<li><a href="#${id}">${html}</a></li>`)
      .join('')}</ul></nav>
    <div class="words">${body.replace(/\{\{([\w.]+)\}\}/g, (_, name) =>
      escape(name === 'prompt' ? prompt : readFileSync(path.join(here, 'blog', name), 'utf8').trim()),
    )}
      <p class="edit"><a href="https://github.com/parekh-akhil/speakmux/issues/new/choose">Something wrong or out of date? Tell us in an issue</a></p>
    </div>
  </div>
</article>
<section class="band more">
  <div class="wrap">
    <h2>Read next</h2>
    <ul class="cards">${post.more.map((other) => card(other, '../')).join('\n')}</ul>
  </div>
</section>`,
      },
    };
  });

  const [first, ...rest] = posts;
  const top = split(first);
  pages.push({
    out: 'blog/index.html',
    values: {
      title: 'Blog: speech-to-text, TTS and voice agents | speakmux',
      description: ABOUT,
      shared: shared(null, 'blog/'),
      body: `<header class="band opens blue list">
  <div class="wrap">
    <h1>Guides for apps that listen and speak</h1>
    <p class="lead">Setups we ran ourselves, and comparisons that say when another tool is the better choice. Each one names what was tried and when.</p>
  </div>
</header>
<section class="band posts">
  <div class="wrap">
    <a class="latest" href="${path.posix.basename(first.out)}">
      <div class="cover ${cover(first).ground}">${cover(first).art}</div>
      <div><h2>${top.heading}</h2><p>${first.description}</p></div>
    </a>
    <ul class="cards">${rest.map((post) => card(post, '../', 'h2')).join('\n')}</ul>
  </div>
</section>`,
    },
  });
  return pages;
}

const ABOUT =
  'Guides and fair comparisons for developers: speech-to-text, text-to-speech and voice agents, self-hosted or in the cloud.';

// For feed readers.
export const feed = (posts, site, escape) => `<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom"><channel>
<title>The speakmux blog</title><link>${site}blog/</link><description>${escape(ABOUT)}</description><language>en</language>
<atom:link href="${site}blog/feed.xml" rel="self" type="application/rss+xml"/>
${posts
  .map(({ headings, out, description, date }) => {
    const address = `${site}${out.replace('.html', '')}`;
    return `<item><title>${escape(headings[0].text)}</title><link>${address}</link><guid>${address}</guid><pubDate>${new Date(date).toUTCString()}</pubDate><description>${escape(description)}</description></item>`;
  })
  .join('\n')}
</channel></rss>
`;

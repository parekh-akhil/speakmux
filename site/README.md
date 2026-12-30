# The site

The landing page, written by hand, the docs, built from the Markdown of the repository, and the blog. Nothing is loaded from
another site, unless Google Analytics is switched on and the visitor says yes ([below](#google-analytics)). Every path is
relative, so it works at the root of a domain and in a folder such as `/speakmux/`.

```sh
cd site
npm ci
npm run build
python3 -m http.server 8123 --bind 127.0.0.1 --directory dist
```

Then open <http://127.0.0.1:8123>. The build stops at a link, an anchor or a picture that leads nowhere, and at a guide
in `docs/` that `docs-menu.mjs` does not know.

| File | What it is |
| --- | --- |
| `index.html` | All the text. The title, the description and the structured data for search are together at the top |
| `site.css` | The look, with the colours and fonts of the web page in `web/` |
| `site.js` | The board of the route, the tabs, the Copy buttons and what moves once when it comes into view. The page can be read without it |
| `talk.js` | The conversation at the top, where sound turns into words. Its lines are a list at the start of the file |
| `docs-page/privacy.html` | The privacy page, linked at the foot of the landing page and of every guide |
| `analytics.js`, `docs-page/privacy-google.html` | The question about Google Analytics and its part of the privacy page. They are on the site only when it is switched on |
| `llms.txt` | A short index for AI agents that land on the site. Its links go to the files of a release on GitHub |
| `wrangler.jsonc`, `_headers` | How Cloudflare serves the site |
| `docs-menu.mjs` | The guides in the menu of the docs, in order, and the folders that stay out of it |
| `docs-page/` | The look, the search and the start page of the docs. Their text is in `docs/` and nowhere else |
| `blog/` | The posts of the blog, and the programs they show |
| `blog.mjs`, `blog-page/`, `blog-covers.mjs` | How posts become pages, their look, and their pictures |
| `share.mjs`, `blog-page/share/` | The picture of a shared link for each post, and what makes it |
| `build.mjs` | Puts it all in `dist/` |
| `audio/recording.wav` | A copy of `testdata/audio/en-long.wav` |
| `img/` | Pictures of the web page, cut from `web/e2e/__screenshots__/visual.spec.ts`, and the picture for shared links |
| `favicon.ico`, `img/icon-96.png`, `img/apple-touch-icon.png` | `img/icon.svg` for browsers and for Google, which shows no SVG in its results. Keep their addresses: Google asks for one that stays |
| `fonts/` | Figtree, Gabarito and JetBrains Mono, and for each greeting (`hello-`) and each line of the conversation (`say-`) the few letters of Noto Sans it needs: a new line in another script needs a new file. `OFL.txt` has their licence |

## Keep it true

The docs follow the Markdown, and so does the prompt for AI agents, which comes from `docs/agents.md`. Change the landing page in the same pull request as what it describes:

- the install commands, from `docs/install.md` and `docs/docker.md`
- the table of services, from `PROVIDERS.md`; a planned provider stays in the line under the table
- the numbers of languages, from `docs/providers/local.md`, and the 22 scripts, from `[language.scripts]` in
  `docs/configuration.md`
- the two answers on the board, which are recordings of the provider tests; `site.js` names the files

## Write a post

1. Add `blog/<address>.md`. The lines at its start are explained in `blog.mjs`; copy them from another post. The address is
   for good: a page that moves loses its place in search.
2. Choose a cover of `blog-covers.mjs` or draw one there.
3. Run `npm run build && node share.mjs` for the picture of shared links. It needs the browser of the tests in `web/`.

A post answers one question that people search for. Its steps were run before it is published, and `tried` says with
what. A comparison names speakmux as ours, says when another tool is the better choice, and gives the day its facts
were read. When they are read again, set `updated`. The newest three posts are on the landing page, and all of them in
`llms.txt`, the sitemap and `blog/feed.xml`.

## Words for search

People look for "OpenAI-compatible" together with speech-to-text and text-to-speech, so these words are in the title, the
`h1` and the description. The name comes first in the title of the landing page: Google takes "speakmux" for a
misspelling until it knows the name. There is no list of keywords in the page, because Google does not read one. The
structured data is a `WebSite`, for the name above a result, and a `SoftwareApplication`.

## The colours

Each colour has one meaning, in the light and in the dark theme, so that people can learn it from the first screen:

| Colour | Meaning | Why this one |
| --- | --- | --- |
| Blue | speakmux itself | speakmux holds people's keys and recordings, and studies of brands link blue with competence |
| Coral | Sound: a voice, a recording, the way it takes | Warm, like a person speaking, and as far from green as the eye needs to tell them apart |
| Green | Text that was written down, and what works | The usual colour of "done" on a screen |
| Yellow | Your next step | The one bright spot on blue. Nothing else is yellow, so it is found first |

The evidence is thin. [A review of the field](https://pmc.ncbi.nlm.nih.gov/articles/PMC4383146) asks for patience before
anyone applies it, because many studies are small. [A study in 30 nations](https://eprints.whiterose.ac.uk/id/eprint/169496/)
found that people link colours and feelings in similar ways, with differences between nations, but a link is not an
effect on what people do. What does not depend on it: one meaning for each colour, a word beside every colour that
says something, and text with a contrast of at least 4.5 to 1.

## Put it online

The site is at <https://speakmux.com>, served by Cloudflare as plain files. Cloudflare reads the repository: a change on
`main` builds the site again, so a change to a guide is online a few minutes after it is merged. When a build fails, the
last one stays.

The build adds the DNS records of both addresses itself. It fails while an old `A`, `AAAA` or `CNAME` record of
`speakmux.com` or `www` is in the way: delete that record in Cloudflare, and run the build again.

| Setting of the build in Cloudflare | Value |
| --- | --- |
| Root directory | `site` |
| Build command | `npm run build:online` |
| Deploy command | `npx wrangler deploy` |

`npm run build:online` adds what needs the full address: the picture of a shared link, the canonical links, `sitemap.xml`
and `robots.txt`. It also adds `404.html` and leaves `.html` out of the links, as the host does with the addresses. To
look at that build with the redirects and headers of the host: `npx wrangler dev`.

### Cloudflare Web Analytics

It is on, with the automatic setup in the Cloudflare dashboard under Analytics > Web analytics: Cloudflare adds its script
to each page as it serves it, so the script is not in this repository. `_headers` lets it load. Its address ends in a
version that changes, so the whole host is allowed there and not one file. It reports to `/cdn-cgi/rum` on the site
itself. To switch it off, disable it in the dashboard, and take it out of `_headers` and the privacy page.

### Google Analytics

It is off. To switch it on, add `GOOGLE_ANALYTICS_ID` with the measurement ID (`G-…`) in Cloudflare, under Settings >
Build > Build variables and secrets of the project, and run the build again. To switch it off, remove it and build again.
It is not in this repository, so that a copy of the site does not count for ours.

With it, the build adds the question to every page, a part to `privacy.html`, and to `_headers` what Google needs. Nothing is asked
of Google before a visitor says yes, "No" is as easy as "Yes", and the answer can be changed on the privacy page. Keep
that page true when a setting in Google Analytics changes: it says that the advertising features are off and that details
are kept for 14 months at most.

### The settings in Cloudflare

`wrangler.jsonc` has the addresses and `_headers` what is sent with each file. Two settings are in the Cloudflare
dashboard only: the redirect rule from `http*://www.*` to `https://${2}`, and "Always Use HTTPS".

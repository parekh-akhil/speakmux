# The site

The landing page, written by hand, and the docs, built from the Markdown of the repository. Nothing is loaded from
another site, and every path is relative, so it works at the root of a domain and in a folder such as `/speakmux/`.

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
| `site.js` | The board at the top, the tabs and the Copy buttons. The page can be read without it |
| `docs-menu.mjs` | The guides in the menu of the docs, in order, and the folders that stay out of it |
| `docs-page/` | The look, the search and the start page of the docs. Their text is in `docs/` and nowhere else |
| `build.mjs` | Puts it all in `dist/` |
| `audio/recording.wav` | A copy of `testdata/audio/en-long.wav` |
| `img/` | Pictures of the web page, cut from `web/e2e/__screenshots__/visual.spec.ts`, and the picture for shared links |
| `fonts/` | Figtree, Gabarito and JetBrains Mono, and for each greeting the few letters of Noto Sans it needs. `OFL.txt` has their licence |

## Keep it true

The docs follow the Markdown. Change the landing page in the same pull request as what it describes:

- the install commands, from `docs/install.md` and `docs/docker.md`
- the table of services, from `PROVIDERS.md`; a planned provider stays in the line under the table
- the numbers of languages, from `docs/providers/local.md`, and the 22 scripts, from `[language.scripts]` in
  `docs/configuration.md`
- the two answers on the board, which are recordings of the provider tests; `site.js` names the files

## Put it online

Build it with the address it will have, ending in a slash:

```sh
SITE_URL=https://example.org/speakmux/ npm run build
```

That adds what needs a full address: the picture of a shared link, the canonical links, `sitemap.xml` and `robots.txt`.
Then serve `dist/`.

# The landing page

One static page: no build step, no packages and nothing loaded from another site. Every path in it is relative, so it
works at the root of a domain and in a folder such as `/speakmux/`.

To see it, run this in `site/` and open <http://127.0.0.1:8123>:

```sh
python3 -m http.server 8123 --bind 127.0.0.1
```

| File | What it is |
| --- | --- |
| `index.html` | All the text. The title, the description and the structured data for search are together at the top |
| `site.css` | The look, with the colours and fonts of the web page in `web/` |
| `site.js` | The board at the top, the tabs and the Copy buttons. The page can be read without it |
| `audio/recording.wav` | A copy of `testdata/audio/en-long.wav` |
| `img/` | Pictures of the web page, cut from `web/e2e/__screenshots__/visual.spec.ts`, and the picture for shared links |
| `fonts/` | Figtree, Gabarito and JetBrains Mono, and for each greeting the few letters of Noto Sans it needs. `OFL.txt` has their licence |

## Keep it true

Change the page in the same pull request as what it describes:

- the install commands, from `docs/install.md` and `docs/docker.md`
- the table of services, from `PROVIDERS.md`; a planned provider stays in the line under the table
- the numbers of languages, from `docs/providers/local.md`, and the 22 scripts, from `[language.scripts]` in
  `docs/configuration.md`
- the two answers on the board, which are recordings of the provider tests; `site.js` names the files

## Before it goes online

A shared link shows `img/share.png` only when `og:image` in `index.html` has the full address of the picture. Set it,
and add `<link rel="canonical">`, once the address of the page is known.

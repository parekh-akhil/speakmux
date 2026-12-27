# Where the usage counts arrive

A gateway whose owner turned on [usage counts](../docs/telemetry.md) sends one small report a week to
`https://counts.speakmux.com/v1/report`. This folder is the program that takes it: a Cloudflare Worker with a D1
database.

- `src/report.js` checks a report against `src/fields.json`. Anything that is not exactly a report is refused, and
  nothing of it is kept.
- `src/worker.js` adds it to the totals of its week and throws it away. Each field is counted on its own, so the
  totals cannot say which values came together.
- `wrangler.jsonc` turns the logs of requests off, because a log would hold the addresses they come from.

A test of the gateway compares `src/fields.json` with what it sends. When you change what is sent, kept or logged,
change `docs/telemetry.md` in the same pull request: it is what people agreed to.

## Try it

```sh
npm ci
npm test
npx wrangler dev
```

The tests run the Worker in Cloudflare's own runtime on your computer. They need no account.

## Put it online

It is a Worker of its own, `speakmux-counts`, beside the one of the site in `../site`. Neither deploys the other: each
has its own folder, name and address, and its build watches its own folder. In the Cloudflare dashboard, under
**Workers & Pages**, create an application from this repository with:

| Setting | Value |
| --- | --- |
| Name | `speakmux-counts` |
| Root directory | `counts` |
| Build command | None |
| Deploy command | `npx wrangler deploy` |
| Builds for branches other than `main` | Off |
| Build watch paths, include | `counts/*` |

The first deployment makes the database and the address, and the first report makes the tables. In the build of
the site, exclude `counts/*`, so that a change here does not build the site again.

`curl -i https://counts.speakmux.com/` then answers with a line of text.

The free plan of Cloudflare writes 100,000 rows a day. A report writes about 13, so it has room for about 35,000
gateways a week, spread over five days as they send. Past it, reports are refused until midnight UTC, and the
gateways try again.

## Read the totals

In the dashboard, open the database under **Storage & databases**, **D1**, and its **Console**:

```sql
-- How many gateways reported in each week
SELECT week, reports FROM totals WHERE field = 'reports' ORDER BY week DESC;

-- One week in full
SELECT field, value, reports FROM totals WHERE week = '2027-01-04' ORDER BY field, reports DESC;
```

# speakmux web

The React and TypeScript dashboard for speakmux. This folder currently holds the toolchain and a
minimal shell; the dashboard itself arrives in milestone 4.

## Requirements

Node.js `^22.22.2`, `^24.15.0` or `>=26.0.0` (the `engines` field in `package.json`), and npm.
CI runs Node 22, the lowest supported major version.

## Scripts

Run these from this folder after `npm ci`.

| Script                 | What it does                                           |
| ---------------------- | ------------------------------------------------------ |
| `npm run dev`          | Start the Vite dev server                              |
| `npm run build`        | Type-check, then build the production bundle to `dist` |
| `npm run lint`         | ESLint, with zero warnings allowed                     |
| `npm run format:check` | Check formatting with Prettier                         |
| `npm run format`       | Format all files with Prettier                         |
| `npm run typecheck`    | Run the TypeScript compiler without emitting files     |
| `npm test`             | Run the Vitest suite once                              |

Every change must pass `lint`, `format:check`, `typecheck`, `test` and `build`.

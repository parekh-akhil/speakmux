# Contributing to speakmux

Thank you for helping. speakmux is a gateway for speech-to-text and
text-to-speech providers, with a React dashboard. This page tells you how to set
up, what to check before a pull request, and what we expect from code and
documentation.

By taking part you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
To report a security problem, read [SECURITY.md](SECURITY.md) first. Do not open
a public issue for it.

The project is at the design stage. Read [docs/design.md](docs/design.md) to see
where it is going, and the [decision records](docs/adr/README.md) to see why
some choices were made.

## Ways to help

- Ask a question or suggest a feature in an issue.
- Request a provider with the provider request form.
- Add a provider manifest or correct an existing one. The guide is
  [docs/contributing/add-a-provider.md](docs/contributing/add-a-provider.md).
- Fix a bug or improve the documentation.

For a large change, open an issue first so we can agree on the approach before
you write code.

## Set up

You need:

- **Rust.** Install it with [rustup](https://rustup.rs). `rust-toolchain.toml`
  selects the latest `stable` release, with `rustfmt` and `clippy`, so `cargo`
  picks it up on its own. The minimum supported Rust version is `1.100` and the
  edition is 2024; CI tests both the latest stable and `1.100`.
- **Node.js and npm**, only if you work in `web/`. Use Node `^22.22.2`,
  `^24.15.0` or `>=26.0.0`, the range in `web/package.json`.
- **cargo-deny**, to check licences: `cargo install cargo-deny --locked`.

Then clone the repository and build:

```sh
git clone https://github.com/parekh-akhil/speakmux.git
cd speakmux
cargo build --workspace
```

### Repository tasks with `cargo xtask`

`cargo xtask` runs maintenance commands from the `xtask` crate:

| Command | What it does |
| --- | --- |
| `cargo xtask check-manifests` | Checks every provider manifest, and the tests, recordings and pages that back its capabilities, against the repository rules. It asks Cargo for the list of compiled tests in `speakmux-providers`. Prints `N manifests ok` on success. |
| `cargo xtask gen-providers` | Writes `PROVIDERS.md` from the provider manifests. |
| `cargo xtask gen-providers --check` | Fails if `PROVIDERS.md` is out of date. Writes nothing. |

Each command works on this repository by default. Add `--repo-root <path>` to run
it on another checkout, for example `cargo xtask check-manifests --repo-root ../other`.

### The dashboard in `web/`

Run these from `web/`. The full list is in [web/README.md](web/README.md).

| Command | What it does |
| --- | --- |
| `npm ci` | Install the locked dependencies. |
| `npm run dev` | Start the Vite dev server. |
| `npm run lint` | ESLint, with zero warnings allowed. |
| `npm run format` | Format all files with Prettier. |
| `npm run format:check` | Check formatting with Prettier. |
| `npm run typecheck` | Run the TypeScript compiler without emitting files. |
| `npm test` | Run the Vitest suite once. |
| `npm run build` | Type-check, then build the production bundle. |

## Check your work before a pull request

Run this list from the repository root. Continuous integration (CI) runs the
same list on every pull request, so a change that passes here should pass there.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked
cargo xtask check-manifests
cargo xtask gen-providers --check
cargo deny check
```

`--locked` makes Cargo fail instead of changing `Cargo.lock`, as CI does. If you
changed a dependency on purpose, run the command once without it and commit the
updated `Cargo.lock`.

Then run this list in `web/`:

```sh
npm ci
npm run lint
npm run format:check
npm run typecheck
npm test
npm run build
```

If you did not touch `web/`, you can skip the second list. If `cargo fmt` or
`npm run format:check` fails, run `cargo fmt --all` or `npm run format` and
commit the result.

Tests run without any provider key. Never add a test that needs one.

## Code rules

Rust:

- Format with `rustfmt` and fix every `clippy` warning. Warnings are errors.
- Do not use `unwrap`, `expect`, `panic!`, `todo!()`, `unimplemented!()`,
  `unreachable!()` or `dbg!` outside tests. The workspace lint policy in `Cargo.toml` denies them.
  Return a typed error instead. Library errors use `thiserror`.
- `unsafe` code is forbidden.
- Test files start with a `//!` line that says what the file tests, and then
  this line, because the lint policy denies those calls outside tests:

  ```rust
  //! Parsing of provider manifests into typed values.
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
  ```

- Do not leave commented-out code or half-built features on `main`. Record
  unfinished provider work as `planned` or `partial` in the provider's manifest.
- Use the latest stable version of a crate unless you have a reason not to, and
  say why in the pull request.

Dependencies:

- Every dependency must have a permissive licence. `cargo deny check` allows
  only MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Unicode-3.0, Zlib and
  MPL-2.0. Do not add a GPL dependency.
- Dependencies must come from crates.io. Git and other registries are refused
  (see `deny.toml`).

TypeScript:

- Strict mode is on. Do not use `any`.
- ESLint and Prettier must pass with no warnings.

Files:

- All text files use LF line endings (`.gitattributes` enforces this) and follow
  `.editorconfig`.
- Generated files, such as `PROVIDERS.md`, must be identical on Windows and
  Linux. Do not edit them by hand. Run `cargo xtask gen-providers`.

## Documentation

- Every public Rust item has a doc comment. `missing_docs` is denied for the
  whole workspace, and `RUSTDOCFLAGS="-D warnings" cargo doc` fails on broken
  links. A function that can fail says how its errors arise, in an `# Errors`
  section.
- Exported TypeScript functions, components and types have TSDoc comments.
- A change that alters behaviour, a command or a manifest rule updates the
  documentation in the same pull request.
- Write plain language and short sentences. The reader may not know the
  project.

## Commits and pull requests

Write commit messages in the
[Conventional Commits](https://www.conventionalcommits.org) format:

```
<type>(<optional scope>): <description>

<optional body>
```

Common types are `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `chore` and
`ci`. For example: `fix(xtask): report I/O errors as findings instead of passing`.

Keep a pull request to one topic. Fill in the pull request template. It asks you
to confirm that:

- tests are added or updated;
- doc comments and docs are updated;
- the manifest is updated and `cargo xtask check-manifests` passes;
- `PROVIDERS.md` is regenerated;
- there are no secrets in code or recordings.

Add a line to the `Unreleased` section of [CHANGELOG.md](CHANGELOG.md) for any
change a user or contributor would notice.

## How a provider moves from `planned` to `done`

Each provider has a `provider.toml` manifest that records, for every
capability, one status: `planned`, `partial`, `unsupported` or `done`.
`PROVIDERS.md` is generated from the manifests, so it shows the true state.

- A new capability starts as `planned`.
- It becomes `partial` when it is built but has known gaps, or when it is
  covered only by recorded-response tests.
- It becomes `done` only after a smoke test and an end-to-end test both pass
  against the real provider. The manifest then records the date of the last
  passing live run in `live_verified`, and the provider has a compiled test
  named `cap_<section>_<key>`.
- It is `unsupported` when the provider cannot do it. A note says why.

The full rules, the capability list and the release bar are in
[docs/contributing/add-a-provider.md](docs/contributing/add-a-provider.md).
Adapter code and the recorded-response test harness come in a later milestone.
Until then you can add or correct manifests.

## Decisions

A choice that is hard to reverse, and that a new contributor would ask about,
gets a decision record in `docs/adr/`. See [docs/adr/README.md](docs/adr/README.md).

## Licence

By contributing you agree that your contribution is licensed under the
[Apache-2.0](LICENSE) licence, the same as the project.

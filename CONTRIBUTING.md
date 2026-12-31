# Contributing to speakmux

Thank you for helping. speakmux is a gateway for speech-to-text and
text-to-speech providers, with a React dashboard. This page tells you how to set
up, what to check before a pull request, and what we expect from code and
documentation.

By taking part you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
To report a security problem, read [SECURITY.md](SECURITY.md) first. Do not open
a public issue for it.

[README.md](README.md) says what speakmux does today. Read
[docs/design.md](docs/design.md) to see where the project is going, and the
[decision records](docs/adr/README.md) to see why some choices were made.

## Ways to help

- Ask a question or suggest a feature in an issue.
- Request a provider with the provider request form.
- Add a provider, or correct the manifest or the documentation page of an
  existing one. The guide is
  [docs/contributing/add-a-provider.md](docs/contributing/add-a-provider.md).
  You need your own account with the provider to run its live tests.
- Fix a bug or improve the documentation.
- Fix one of the limits in [KNOWN_ISSUES.md](KNOWN_ISSUES.md). Each entry says
  what a fix would need.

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
| `cargo xtask web` | Installs the packages of the web page and builds it into `web/dist`, for the gateway to embed. |
| `cargo xtask gen-providers` | Writes `PROVIDERS.md` from the provider manifests. |
| `cargo xtask gen-providers --check` | Fails if `PROVIDERS.md` is out of date. Writes nothing. |
| `cargo xtask licences --out <file>` | Writes the licence texts of everything a release ships. Add `--features local-speech` for the build that has it. It needs the built web page. |
| `cargo xtask local-engine` | Fetches the speech library for your computer (25 MB, on Windows 130 MB) into `.local-engine/` and compares its checksum. `--all-features` and `--features local-speech` need it. |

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
| `npm run size` | Check the size budgets, after `build`. |
| `npm run licences` | Check the licence of every package the page ships, after `build`. |
| `npm run test:e2e` | The browser tests, against the gateway built with the page. |
| `npm run test:lighthouse` | Lighthouse on every page, against the speed and accessibility budgets. |

## Check your work before a pull request

Run this list from the repository root. It is the full list this project
holds a change to. Continuous integration (CI) runs the same list on every pull
request, so a change that passes here should pass there.

```sh
cargo xtask local-engine
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo test --workspace --locked
cargo check -p speakmux-core --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked
cargo deny check
cargo xtask check-manifests
cargo xtask gen-providers --check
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

Clippy and the tests run twice, with `--all-features` and without. The test
kit for providers is behind the `testkit` feature of `speakmux-core`, and the
speech library behind `local-speech` of `speakmux`: with the
flag every command builds them, and without the flag the workspace is checked
with the features each crate asks for. `cargo check -p speakmux-core --locked`
builds the core crate on its own with its default features.

Every test in these lists runs without a provider key and without network
access. A test that calls a real provider is a live test, and it follows the
rules in the next section.

## Live tests

A live test calls a real provider with a real key. Live tests are how a
provider's capabilities are checked and how its recordings are made.

- A live test is marked `#[ignore]` and its name starts with `live_`, for
  example `live_stt_sync`. `cargo test` skips it, and CI never runs it.
- It reads the key from an environment variable, such as `GROQ_API_KEY`. It
  fails with a clear message when the variable is not set, before it makes a
  call or writes a file.
- You need your own account with the provider. The project does not share
  keys.
- Never commit a key. Never put one in code, a test, a recording, an issue or
  a pull request. Do not print one in test output.
- Run live tests one at a time and seldom. Every call counts against your
  key's limits and may cost money.

This is the command for Groq's live tests. The documentation page of a
provider that has live tests gives the command for that provider:

```sh
cargo test -p speakmux-providers --lib groq::live -- --ignored --test-threads=1
```

To save the answers as recordings, set the environment variable
`SPEAKMUX_RECORD` to `1` for that run. Any other value saves nothing.

A maintainer runs a provider's live tests again, with their own account,
before a capability of that provider is marked `done`.

## End-to-end run

The end-to-end run calls a running gateway with the official OpenAI Python
SDK, and the gateway calls the real provider. It covers the public API and a
chain. The script is `scripts/e2e/openai_sdk.py`, and
[scripts/e2e/README.md](scripts/e2e/README.md) says how to run it. It has a
run for Groq, Deepgram, Gemini, Gnani, OpenAI and Sarvam. It needs a key, uses some of its quota and is never run in CI. The
rules for keys above hold for it too.

## Recordings

A recording is a provider's answer, kept in the provider's `recordings/`
folder so that tests can replay it without a key. These rules hold for every
recording:

- It is a real answer from the provider, captured by a live test with your
  own account. The one exception is an answer you must not provoke, such as a
  rate limit: build it from the provider's documented answer and say so in
  the recording's `note`.
- Request headers are never stored.
- Only these response headers are stored: `content-type`, `retry-after`, and
  names that start with `x-ratelimit-`.
- A recording never holds a credential. The function that saves a recording
  refuses to write one that contains the key the call was made with.
- A recording never holds a value that identifies an account, such as a
  request id, an organisation id or an email address. Replace such a value
  before the answer is saved, change nothing else, and say what you replaced
  in the recording's `note`.
- Read every new or changed recording before you commit it.

The guide,
[docs/contributing/add-a-provider.md](docs/contributing/add-a-provider.md),
shows how a live test makes a recording.

## Test audio

Speech clips for tests are in `testdata/audio/`.
[testdata/audio/README.md](testdata/audio/README.md) lists them. To add a
clip:

- Record your own voice, or use audio that you have the right to release
  under Apache-2.0.
- Do not add speech that a vendor's engine synthesised.
- Say nothing personal in a clip.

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
  MPL-2.0, and one more each for three packages that `deny.toml` names. Do not add a GPL
  dependency.
- Dependencies must come from crates.io. Git and other registries are refused
  (see `deny.toml`). There is one exception, the ready-made speech library of
  sherpa-onnx, whose version and checksums are in `xtask/src/local_engine.rs`
  ([decision record 0016](docs/adr/0016-local-engines.md)). To move to another
  version, change the version in `Cargo.toml` and the names and checksums there,
  from `checksum.txt` of its release, and run the live tests of
  `crates/speakmux-local`.

TypeScript:

- Strict mode is on. Do not use `any`.
- ESLint and Prettier must pass with no warnings.

Files:

- All text files use LF line endings (`.gitattributes` enforces this) and follow
  `.editorconfig`.
- Generated files, such as `PROVIDERS.md`, must be identical on Windows and
  Linux. Do not edit them by hand. Run `cargo xtask gen-providers`.

## Routing code

How a request moves through a chain is described in
[docs/routing.md](docs/routing.md), and the rules are in
[decision record 0005](docs/adr/0005-routing-retries-and-health.md). The code
is in `crates/speakmux-core/src/routing/`:

| Module | What it does |
| --- | --- |
| `retry` | Says whether a failed target is called again, and after what wait |
| `fallback` | Says whether a chain moves on to its next target or stops |
| `health` | Remembers recent failures and says which target is cooling down |
| `select` | Gives the order of the targets of a step, for each strategy |
| `chain` | Builds a chain from the configuration and the built providers |
| `engine` | Takes one request through a chain |
| `limits` | Says whether a request is within the limits of a model, and whether a long text is spoken in pieces |
| `target`, `time`, `trace` | The name of a target, the random source, and what a chain reports |

The configuration is in `crates/speakmux-core/src/config/`, and the registry
that builds providers from it in `crates/speakmux-providers/src/registry.rs`.

Rules for this code:

- `retry`, `fallback`, `health`, `select` and `limits` do not import each
  other, and each is tested without the engine. The first four are built from
  their own sections of the configuration. `limits` reads the limits a
  provider's manifest gives.
- The engine holds no rule of its own. It asks these parts and does what
  they say; what it adds is the deadline of the step and of the chain. If a
  change needs a new rule, the rule goes into the part it belongs to. A rule
  that two parts need lives where both can read it without importing each
  other: `ProviderError::is_providers_fault` is the example.
- A part that is switched off does nothing: it does not wait, keep anything or
  skip a call. Each part has a test for that.
- No number of decision record 0005 is written in routing code. Each is the
  default of a configuration field.
- A test does not wait and does not use real randomness. The parts are given
  the time as a value. Engine tests pause the tokio clock
  (`#[tokio::test(start_paused = true)]`) and pass a `FixedJitter`.

To add a strategy:

1. Add a case to `Strategy` in `crates/speakmux-core/src/config/types.rs`,
   with its name in `name()` and its place in `ALL`. The loader takes the
   allowed names from there.
2. Give it its order in `Selector::order` in
   `crates/speakmux-core/src/routing/select.rs`. The code does not compile
   until the new case has one. If the strategy must remember something
   between requests, keep it in the selector; it hears of every answer,
   failure and cut call through `record`, `record_failure` and `record_cut`.
3. Test it in `crates/speakmux-core/tests/` beside the `routing_select` tests,
   without the engine.
4. Describe it in [docs/configuration.md](docs/configuration.md) and
   [docs/routing.md](docs/routing.md). A new rule also needs a decision
   record.

The other parts do not change.

To add a provider kind to the registry, add one entry to `TABLE` in
`crates/speakmux-providers/src/registry.rs`: the kind, the sides it serves
(speech to text, text to speech) and the function that builds the adapter,
`Builder::Fixed` for a provider with a fixed address or `Builder::AtBaseUrl`
for one that takes a `base_url`. Tests in `registry_tests.rs` hold the sides
to what the adapter is built with, and require a kind for every provider
folder. Then list the kind in [docs/configuration.md](docs/configuration.md).

## Server code

The HTTP server is the crate `crates/speakmux-server/`. What it answers is
described in [docs/api.md](docs/api.md), and the rules are in
[decision record 0006](docs/adr/0006-http-server-and-public-api.md).

| Module | What it does |
| --- | --- |
| `start`, `listen` | The start in its order, the loop that accepts connections, and the shutdown |
| `app`, `auth`, `body` | The routes and the layers around them: the key check, and the size and time of a body |
| `stt`, `tts`, `models`, `voices` | One module for each endpoint |
| `model`, `routed`, `headers` | Which chain a `model` names, and what an answer says of its routing |
| `error` | The one table of error codes, with the status, the type and the message of each |
| `log` | The line of a request and the lines of its attempts |

Rules for this code:

- The server holds no routing rule. It gives a request to a chain and turns
  what comes back into an answer.
- Every error answer is an `ApiError` with a `Code` of the table. Its message
  is fixed text. It never holds a part of the request, a key, an address or a
  provider's text.
- No header and no log line holds a key, a body, audio or text to speak. A
  model name is written only when it passes `is_shown_model`. The tests put
  markers in all of these and search every answer and line for them.
- No number of decision record 0006 is written in server code, except as the
  default of a configuration field.
- A server test binds `127.0.0.1` on a port the system chooses, and calls
  providers through servers that replay recordings.
- The tables of codes, headers, formats and endpoints in `docs/api.md` are
  compared with the code by `tests/api_page.rs`. Change both together.

To run the gateway from a checkout without installing it, write `cargo run -p speakmux --` in place of
`speakmux`, as in `cargo run -p speakmux -- serve --config config.toml`.
[README.md](README.md#without-the-setup) has a small `config.toml`.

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

For a provider change, also say which live tests you ran and on which day.

Add a line to the `Unreleased` section of [CHANGELOG.md](CHANGELOG.md) for any
change a user or contributor would notice.

## How a provider moves from `planned` to `done`

Each provider has a `provider.toml` manifest that records, for every
capability, one status: `planned`, `partial`, `unsupported` or `done`.
`PROVIDERS.md` is generated from the manifests, so it shows the true state.

- A new capability starts as `planned`.
- It becomes `partial` when it is built but has known gaps, or when recorded
  and live tests pass but the end-to-end run has not been made yet. The provider
  then has a compiled test named `cap_<section>_<key>`.
- It is `unsupported` when the provider cannot do it. A note says why, and the
  provider has a compiled test named `unsupported_<section>_<key>`.
- It becomes `done` only after a live test and an end-to-end run through the
  running gateway both pass against the real provider. A maintainer runs the
  live tests again and sets `done`. The manifest then records the date of the
  last passing live run in `live_verified`.

The end-to-end run has two scripts in `scripts/e2e/`: `openai_sdk.py` covers the
public API and a chain, and `dashboard.py` the playground and the usage log. The
second is newer, and no run of it is recorded yet for the capabilities that are
already `done`. `docs_page` needs no run: it is `done` when the page exists.

The full rules, the capability list and the release bar are in
[docs/contributing/add-a-provider.md](docs/contributing/add-a-provider.md).

## Releases

[docs/contributing/release.md](docs/contributing/release.md) has the steps. `packaging/` holds what makes the
downloads and the Docker image, and the workflow `Release` runs it.

## Decisions

A choice that is hard to reverse, and that a new contributor would ask about,
gets a decision record in `docs/adr/`. See [docs/adr/README.md](docs/adr/README.md).

## Licence

By contributing you agree that your contribution is licensed under the
[Apache-2.0](LICENSE) licence, the same as the project.

# speakmux Milestone 1 (Foundation) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A public repository where every later line of code lands inside enforced standards: a Rust workspace, a web skeleton, CI, the provider manifest schema with its checker and generated status table, and the contributor documents.

**Architecture:** A Cargo workspace with `speakmux-core` (manifest types and validation), `speakmux-providers` (provider folders, each with a `provider.toml`), the `speakmux` binary (version only for now) and `xtask` (manifest checks and `PROVIDERS.md` generation). A Vite + React + TypeScript app in `web/`. One GitHub Actions workflow runs every check on every pull request.

**Tech Stack:** Rust (stable, MSVC toolchain on Windows), serde + toml, clap, thiserror, cargo-deny; React, Vite, TypeScript strict, ESLint, Prettier, Vitest; GitHub Actions.

**Spec:** `docs/design.md` in this repository (copied in by Task 1 from the owner's private draft). Sections 5 (workspace), 7 (manifests) and 8 (standards) are the ones this milestone implements.

## Global Constraints

- Licence Apache-2.0; every crate and `web/package.json` declares it.
- No `unwrap`, `expect`, `panic!`, `todo!()`, `unimplemented!()` or `dbg!` outside tests; enforced by workspace clippy lints, not by review.
- `#![deny(missing_docs)]` on every library crate; every public item has a doc comment, fallible functions say how errors arise.
- `clippy` and `rustdoc` warnings are errors in CI.
- TypeScript strict mode, no `any`, exported items carry TSDoc.
- No GPL dependency; `cargo-deny` allows only permissive licences (MIT, Apache-2.0, BSD-2/3-Clause, ISC, Unicode-3.0, Zlib, MPL-2.0).
- Crate versions: use the latest stable release of each crate at implementation time, confirmed in its documentation before use; record the minimum supported Rust version in `rust-toolchain.toml` and `rust-version` and test it in CI.
- All text files are LF (`.gitattributes`), so generated files compare equal on Windows and Linux.
- Conventional commits. No AI attribution lines in commits or pull requests (owner's rule).
- Tests run without any provider key.
- Crates created in this milestone: `speakmux-core`, `speakmux-providers`, `speakmux`, `xtask`. `speakmux-local` and `speakmux-server` are created in the milestones that give them content.

## Review Focus

1. A manifest with an unknown status, an unknown capability key or a missing required key: the checker names the file and the key and exits non-zero; it never panics. (Task 3)
2. A provider folder without a manifest, a manifest whose `id` differs from its folder name, and two manifests with the same `id`: each is reported as its own violation. (Task 4)
3. A capability marked `done` with no `live_verified` date, or with no matching test function: reported, because the owner's rule is that `done` requires a live smoke and end-to-end pass. (Task 4)
4. `PROVIDERS.md` edited by hand or left stale: `gen-providers --check` fails and prints the command that fixes it; output is byte-identical on Windows and Linux. (Task 5)
5. An empty file, a non-UTF-8 file or a TOML syntax error as a manifest: a single clear violation with the parse position, and the remaining manifests are still checked. (Task 4)

---

### Task 0: Development toolchain on the owner's Windows PC

**Files:** none in the repository.

Rust is not installed on this PC. The MSVC toolchain is required because the local speech library used in milestone 6 ships prebuilt Windows libraries for MSVC only.

- [ ] **Step 1: Install** Visual Studio Build Tools with the "Desktop development with C++" workload, then `rustup` with the stable MSVC toolchain plus `rustfmt` and `clippy`. This is a multi-gigabyte, administrator-level install: get the owner's go-ahead first.
- [ ] **Step 2: Verify.** Run `rustc --version`, `cargo --version`, `cargo clippy --version`. Expected: three version lines, host `x86_64-pc-windows-msvc`.
- [ ] **Step 3: Install** `cargo-deny` with `cargo install cargo-deny --locked`. Verify with `cargo deny --version`.

### Task 1: Workspace skeleton and enforced lints

**Files:**
- Create: `Cargo.toml` (workspace), `rust-toolchain.toml`, `rustfmt.toml`, `deny.toml`, `.gitattributes`, `.editorconfig`
- Create: `crates/speakmux-core/Cargo.toml`, `crates/speakmux-core/src/lib.rs`
- Create: `crates/speakmux-providers/Cargo.toml`, `crates/speakmux-providers/src/lib.rs`
- Create: `crates/speakmux/Cargo.toml`, `crates/speakmux/src/main.rs`
- Create: `xtask/Cargo.toml`, `xtask/src/main.rs`, `.cargo/config.toml` (alias `xtask = "run --package xtask --"`)
- Create: `docs/design.md`, `docs/research/providers-2026-12.md`
- Test: `crates/speakmux/tests/cli.rs`

**Interfaces:**
- Produces: workspace lint table `[workspace.lints]` that every crate inherits with `lints.workspace = true`; `cargo xtask <subcommand>` entry point (clap, subcommands added by Tasks 4 and 5); binary `speakmux --version`.

- [ ] **Step 1: Copy the design and research documents** from the owner's private drafts (locations given to the implementer separately) into `docs/design.md` and `docs/research/providers-2026-12.md`. Reword every mention of the owner's earlier private speech service so that no private project, device or path is named; fix the link from the design to the research file. Change the status line to "approved 2026-12-10".
- [ ] **Step 2: Write the failing test** in `crates/speakmux/tests/cli.rs`:

```rust
#[test]
fn version_flag_prints_name_and_version() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_speakmux"))
        .arg("--version")
        .output()
        .expect("binary runs");
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).expect("utf-8");
    assert_eq!(text.trim(), format!("speakmux {}", env!("CARGO_PKG_VERSION")));
}
```

- [ ] **Step 3: Run it.** `cargo test -p speakmux`. Expected: fails to compile (no workspace yet).
- [ ] **Step 4: Create the workspace.** Workspace `Cargo.toml` with `resolver = "2"`, shared `[workspace.package]` (`version = "0.0.0"`, `edition`, `license = "Apache-2.0"`, `repository`, `rust-version`), and:

```toml
[workspace.lints.rust]
missing_docs = "deny"
unsafe_code = "forbid"

[workspace.lints.clippy]
all = { level = "deny", priority = -1 }
unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
```

Tests opt out with `#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]` at the top of each test file. `speakmux-providers/src/lib.rs` holds only its crate doc comment. `speakmux` `main.rs` is a clap command with `--version` and no subcommands yet. `xtask/src/main.rs` is a clap command with no subcommands yet; `publish = false`.
- [ ] **Step 5: Write `deny.toml`** with the licence allow-list from Global Constraints, `[advisories]` denying vulnerabilities, and `[bans] multiple-versions = "warn"`. Write `.gitattributes` with `* text=auto eol=lf`.
- [ ] **Step 6: Verify.** Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check`. Expected: all pass; the test from Step 2 passes.
- [ ] **Step 7: Commit.** `chore: cargo workspace, lint policy and design documents`.

### Task 2: Manifest types

**Files:**
- Create: `crates/speakmux-core/src/manifest/mod.rs`, `crates/speakmux-core/src/manifest/types.rs`, `crates/speakmux-core/src/manifest/capability.rs`
- Test: `crates/speakmux-core/tests/manifest_parse.rs`, fixtures in `crates/speakmux-core/tests/fixtures/`

**Interfaces:**
- Produces, all in `speakmux_core::manifest`:
  - `pub fn parse(text: &str) -> Result<Manifest, ManifestError>`
  - `pub struct Manifest { pub schema: u32, pub id: String, pub name: String, pub homepage: String, pub docs: String, pub terms: String, pub auth: Auth, pub tracking_issue: Option<u32>, pub stt: Option<Section>, pub tts: Option<Section>, pub common: Section, pub models: Vec<Model> }`
  - `pub struct Section { pub capabilities: BTreeMap<String, Capability> }`
  - `pub struct Capability { pub status: Status, pub note: Option<String>, pub live_verified: Option<Date> }`
  - `pub enum Status { Done, Partial, Planned, Unsupported }` (TOML: `done`, `partial`, `planned`, `unsupported`)
  - `pub enum Auth { None, Bearer, HeaderKey, Basic, Signed, TokenExchange }` (TOML kebab-case)
  - `pub struct Model { pub id: String, pub kind: Kind, pub group: Group, pub badge: Option<String>, pub languages: Vec<String>, pub max_clip_seconds: Option<u32>, pub max_bytes: Option<u64>, pub max_chars: Option<u32>, pub input_formats: Vec<String>, pub output_formats: Vec<String>, pub price: Option<Price> }`
  - `pub enum Kind { Stt, Tts }`, `pub enum Group { Free, Paid }`
  - `pub struct Price { pub amount: f64, pub unit: PriceUnit, pub as_of: Date }`, `pub enum PriceUnit { UsdPerAudioHour, UsdPerMillionChars, InrPerAudioHour, InrPerMillionChars }`
  - `pub const STT_CAPABILITIES: &[&str] = &["sync", "language_hint", "language_detect", "prompt", "word_timestamps", "verbose", "confidence", "max_clip"];`
  - `pub const TTS_CAPABILITIES: &[&str] = &["synthesis", "voices", "speed", "format_wav", "format_pcm", "format_mp3", "format_opus", "chunking"];`
  - `pub const COMMON_CAPABILITIES: &[&str] = &["error_mapping", "quota_detection", "multi_credential", "outbound_proxy", "passthrough", "cost_estimate", "recorded_tests", "live_test", "docs_page"];`
  - `pub const SCHEMA_VERSION: u32 = 1;`
  - `ManifestError` (thiserror) with variants `Toml { message: String, line: Option<usize> }` and `Empty`.
  - `Date` is a calendar-date type from a date crate that passes `cargo-deny`, serialised as `YYYY-MM-DD`.

The TOML shape these types read:

```toml
schema = 1
id = "example"
name = "Example Speech"
homepage = "https://example.com"
docs = "https://example.com/docs"
terms = "https://example.com/terms"
auth = "header-key"
tracking_issue = 12

[stt.capabilities]
sync = { status = "done", live_verified = "2026-12-20" }
language_hint = { status = "planned", note = "after milestone 5" }

[common.capabilities]
error_mapping = { status = "partial", note = "quota errors not yet distinguished" }

[[models]]
id = "example-1"
kind = "stt"
group = "free"
badge = "$200 credit"
languages = ["en", "hi", "gu"]
max_clip_seconds = 30
input_formats = ["wav", "mp3"]
price = { amount = 0.26, unit = "usd_per_audio_hour", as_of = "2026-12-10" }
```

- [ ] **Step 1: Write failing tests** in `manifest_parse.rs`: `parses_full_manifest` (the example above parses; `stt.capabilities["sync"].status == Status::Done`, `live_verified` is 2026-12-20, `tts` is `None`, `models[0].group == Group::Free`, `price.unit == PriceUnit::UsdPerAudioHour`); `rejects_unknown_status` (`status = "finished"` gives `ManifestError::Toml` whose message contains `finished`); `rejects_unknown_top_level_key` (`deny_unknown_fields`); `empty_input_is_empty_error` (`""` and whitespace give `ManifestError::Empty`); `syntax_error_reports_line` (`line` is `Some`).
- [ ] **Step 2: Run.** `cargo test -p speakmux-core`. Expected: compile failure (module missing).
- [ ] **Step 3: Implement** the types and `parse` with serde derive and `#[serde(deny_unknown_fields)]` on every struct. Every public item gets a doc comment; `parse` documents both error cases.
- [ ] **Step 4: Run.** `cargo test -p speakmux-core` and `cargo doc -p speakmux-core --no-deps` with `RUSTDOCFLAGS="-D warnings"`. Expected: pass, no warnings.
- [ ] **Step 5: Commit.** `feat(core): provider manifest types and parser`.

### Task 3: Manifest validation

**Files:**
- Create: `crates/speakmux-core/src/manifest/validate.rs`
- Test: `crates/speakmux-core/tests/manifest_validate.rs`

**Interfaces:**
- Consumes: Task 2 types and capability constants.
- Produces: `pub fn validate(manifest: &Manifest) -> Vec<Violation>`; `pub struct Violation { pub rule: Rule, pub key: String, pub message: String }`; `pub enum Rule { SchemaVersion, UnknownCapability, MissingCapability, NoteRequired, LiveVerifiedRequired, LiveVerifiedNotAllowed, NoSpeechSection, ModelKindWithoutSection, DuplicateModel, PriceUnitMismatch, InvalidId }`. `key` is the dotted path, for example `stt.capabilities.sync`.

Rules, one test each (test name = rule name in snake case, asserting exactly one violation with that `Rule` and `key`):

| Rule | Violated when |
|---|---|
| `SchemaVersion` | `schema != SCHEMA_VERSION` |
| `InvalidId` | `id` is not a snake_case Rust identifier (a lowercase ASCII letter, then lowercase ASCII letters, digits and `_`) |
| `NoSpeechSection` | both `stt` and `tts` are absent |
| `UnknownCapability` | a section has a key not in its constant list |
| `MissingCapability` | a present section lacks a key from its constant list (every capability must be stated) |
| `NoteRequired` | status is `partial`, `planned` or `unsupported` and `note` is absent or blank |
| `LiveVerifiedRequired` | status is `done` and `live_verified` is absent |
| `LiveVerifiedNotAllowed` | status is `planned` or `unsupported` and `live_verified` is present |
| `ModelKindWithoutSection` | a model has `kind = "stt"` but `stt` is absent (same for `tts`) |
| `DuplicateModel` | two models share `id` and `kind` |
| `PriceUnitMismatch` | an STT model priced per characters, or a TTS model priced per audio hour |

- [ ] **Step 1: Write the eleven failing tests** plus `valid_manifest_has_no_violations` and `reports_all_violations_not_just_first` (a manifest breaking three rules returns three violations).
- [ ] **Step 2: Run.** `cargo test -p speakmux-core --test manifest_validate`. Expected: compile failure.
- [ ] **Step 3: Implement `validate`.** It never returns early; it collects every violation.
- [ ] **Step 4: Run.** Expected: all pass.
- [ ] **Step 5: Commit.** `feat(core): manifest validation rules`.

### Task 4: `cargo xtask check-manifests`

**Files:**
- Create: `xtask/src/check.rs`, `xtask/src/discover.rs`
- Modify: `xtask/src/main.rs` (add subcommand)
- Test: `xtask/tests/check.rs`, fixture trees under `xtask/tests/fixtures/`

**Interfaces:**
- Consumes: `speakmux_core::manifest::{parse, validate, Manifest, Status}`.
- Produces:
  - `pub fn discover(providers_src: &Path) -> Vec<ProviderDir>`; `pub struct ProviderDir { pub dir_name: String, pub path: PathBuf, pub manifest_text: Option<Result<String, String>> }` (a folder is a provider folder if it is a direct child of `crates/speakmux-providers/src/`).
  - `pub fn check(repo_root: &Path) -> Vec<Finding>`; `pub struct Finding { pub file: PathBuf, pub message: String }`.
  - `pub fn load_valid(repo_root: &Path) -> Result<Vec<Manifest>, Vec<Finding>>` (sorted by `id`; used by Task 5).
  - CLI: `cargo xtask check-manifests` prints one line per finding as `path: message`, exits 1 if any, 0 with `N manifests ok` otherwise.

Repository-level rules on top of `validate`:

1. A provider folder without `provider.toml`.
2. Manifest `id` differs from its folder name.
3. Two manifests with the same `id`.
4. A capability with status `done` needs a function named `cap_<section>_<key>` (for example `cap_stt_sync`) in that provider's `tests.rs`; `unsupported` needs `unsupported_<section>_<key>`. Detection is a text search for `fn <name>(` in the file; a missing `tests.rs` counts as no functions.
5. Unreadable, non-UTF-8 or unparsable manifest: one finding with the parse line, and checking continues with the other folders.

- [ ] **Step 1: Build fixture trees**, each a miniature repo root with `crates/speakmux-providers/src/...`: `ok` (two valid providers), `missing_manifest`, `id_mismatch`, `duplicate_id`, `done_without_test`, `unsupported_without_test`, `bad_toml`, `not_utf8`, `empty_src` (no providers).
- [ ] **Step 2: Write failing tests**, one per fixture, asserting the number of findings and that each message contains the provider id and the capability or rule name. `ok` and `empty_src` give zero findings. `bad_toml` plus a second valid provider in the same tree gives exactly one finding.
- [ ] **Step 3: Run.** `cargo test -p xtask`. Expected: compile failure.
- [ ] **Step 4: Implement** `discover`, `check`, `load_valid` and the subcommand.
- [ ] **Step 5: Run** `cargo test -p xtask` and `cargo xtask check-manifests` at the repository root. Expected: tests pass; the command prints `0 manifests ok` and exits 0.
- [ ] **Step 6: Commit.** `feat(xtask): check-manifests`.

### Task 5: `cargo xtask gen-providers` and `PROVIDERS.md`

**Files:**
- Create: `xtask/src/gen.rs`, `PROVIDERS.md`
- Modify: `xtask/src/main.rs`
- Test: `xtask/tests/gen.rs`

**Interfaces:**
- Consumes: `load_valid` from Task 4.
- Produces: `pub fn render(manifests: &[Manifest]) -> String`; CLI `cargo xtask gen-providers` (writes `PROVIDERS.md`) and `cargo xtask gen-providers --check` (exits 1 with `PROVIDERS.md is out of date; run: cargo xtask gen-providers` if the file differs).

Output format, fixed so it is stable:
- A header line `<!-- Generated by cargo xtask gen-providers. Do not edit. -->`, then `# Provider status`.
- A legend: `✅ done · 🟡 partial · ⏳ planned · ➖ unsupported`.
- Section `## Speech-to-text`: one row per provider that has `stt`, columns = provider name (linked to homepage), group badge, then one column per `STT_CAPABILITIES` key in constant order.
- Section `## Text-to-speech`: the same with `TTS_CAPABILITIES`.
- Section `## Common`: all providers, `COMMON_CAPABILITIES`.
- Section `## Notes`: for every capability that is not `done`, a bullet `provider · section.key: note`, sorted by provider then key.
- With no providers each table is replaced by the line `No providers yet.`
- LF line endings and a single trailing newline.

The group badge for a provider's STT row is `Free` if any of its STT models has `group = "free"`, otherwise `Paid`; the first non-empty `badge` among those models follows in parentheses.

- [ ] **Step 1: Write failing tests:** `renders_empty_state` (exact expected string); `renders_two_providers` (compare against a golden file `xtask/tests/golden/two_providers.md`); `output_is_sorted_and_deterministic` (manifests passed in reverse order give identical output); `check_mode_detects_stale_file` (temp dir with a stale `PROVIDERS.md` gives exit 1 and the fix command in the output); `uses_lf_only` (no `\r` in output).
- [ ] **Step 2: Run.** Expected: compile failure.
- [ ] **Step 3: Implement** `render` and both CLI modes.
- [ ] **Step 4: Generate.** Run `cargo xtask gen-providers`; commit the resulting `PROVIDERS.md` (empty state).
- [ ] **Step 5: Run** `cargo test -p xtask` and `cargo xtask gen-providers --check`. Expected: pass, exit 0.
- [ ] **Step 6: Commit.** `feat(xtask): generate PROVIDERS.md from manifests`.

### Task 6: Provider template and "add a provider" guide

**Files:**
- Create: `crates/speakmux-providers/template/provider.toml`, `crates/speakmux-providers/template/README.md`
- Create: `docs/contributing/add-a-provider.md`
- Modify: `xtask/tests/check.rs` (one test)

**Interfaces:**
- Consumes: manifest schema (Task 2), rules (Tasks 3 and 4).
- Produces: a manifest contributors copy. It lives outside `src/`, so `discover` does not list it and it never appears in `PROVIDERS.md`. The Rust adapter template joins it in milestone 2, when the provider traits exist; the guide says so.

- [ ] **Step 1: Write the failing test** `template_manifest_is_valid`: parse `crates/speakmux-providers/template/provider.toml` (its `id` is `template`); assert `validate` returns no violations and every capability in all three sections is `planned` with a note.
- [ ] **Step 2: Run.** Expected: fails (file missing).
- [ ] **Step 3: Write the template manifest:** every key of all three capability lists present with `status = "planned"` and a one-line note saying what the capability means, a commented example model for STT and one for TTS, and a comment block at the top explaining each status and the `live_verified` rule.
- [ ] **Step 4: Write the guide** `docs/contributing/add-a-provider.md`: copy the template folder to `src/<id>/`; fill the manifest; what each capability means (table from the constants); the status rules, including that `done` needs the named test function and a `live_verified` date from a live smoke and end-to-end pass; how to run `cargo xtask check-manifests` and `gen-providers`; the release bar from design section 7; where recordings will go (added in milestone 2).
- [ ] **Step 5: Run** `cargo test -p xtask`. Expected: pass.
- [ ] **Step 6: Commit.** `docs: provider template and add-a-provider guide`.

### Task 7: Web skeleton with enforced standards

**Files:**
- Create: `web/package.json`, `web/tsconfig.json`, `web/vite.config.ts`, `web/eslint.config.js`, `web/.prettierrc.json`, `web/index.html`, `web/src/main.tsx`, `web/src/App.tsx`
- Test: `web/src/App.test.tsx`

**Interfaces:**
- Produces: npm scripts `dev`, `build`, `lint`, `format:check`, `typecheck`, `test`; `App` renders the product name and the two top-level areas named in design section 5.8.

- [ ] **Step 1: Scaffold** a Vite React TypeScript project in `web/`. Set `"strict": true`, `"noUncheckedIndexedAccess": true`, `"noImplicitOverride": true`. ESLint with the TypeScript and React Hooks rule sets and `@typescript-eslint/no-explicit-any: "error"`. `"license": "Apache-2.0"`, `"private": true`.
- [ ] **Step 2: Write the failing test** `App.test.tsx` (Vitest + Testing Library): renders `App`; expects a heading with text `speakmux` and navigation links named `Speech-to-Text` and `Text-to-Speech`.
- [ ] **Step 3: Run.** `npm test` in `web/`. Expected: fails.
- [ ] **Step 4: Implement `App`** with a TSDoc comment: heading, the two navigation links (no routing yet), and a line of text saying the dashboard arrives in milestone 3.
- [ ] **Step 5: Run** `npm run lint`, `npm run format:check`, `npm run typecheck`, `npm test`, `npm run build`. Expected: all pass.
- [ ] **Step 6: Commit.** `chore(web): React + TypeScript skeleton with lint, format and test`.

### Task 8: Contributor and community documents

**Files:**
- Create: `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `CHANGELOG.md`
- Create: `.github/PULL_REQUEST_TEMPLATE.md`, `.github/ISSUE_TEMPLATE/bug.yml`, `.github/ISSUE_TEMPLATE/provider-request.yml`, `.github/ISSUE_TEMPLATE/feature.yml`, `.github/ISSUE_TEMPLATE/config.yml`
- Create: `docs/adr/0001-rust-core-react-ui.md`, `docs/adr/0002-provider-manifests.md`, `docs/adr/0003-bring-your-own-key.md`, `docs/adr/README.md`
- Modify: `README.md`

No test cycle; the reviewer checks content against design section 8.

- [ ] **Step 1: `CONTRIBUTING.md`:** setup (toolchain, `cargo xtask`, `web/` scripts); the full local check list (the same commands CI runs, Task 9); code rules from Global Constraints; documentation rule (doc comment on every public item, docs change in the same pull request); commit format; how a provider moves from `planned` to `done`; link to the add-a-provider guide.
- [ ] **Step 2: `CODE_OF_CONDUCT.md`:** Contributor Covenant 2.1, contact set to GitHub private reporting. `SECURITY.md`: report through GitHub private vulnerability reporting; never post provider keys in issues. `CHANGELOG.md`: Keep a Changelog format with an `Unreleased` section listing this milestone.
- [ ] **Step 3: Pull request template** with checkboxes: tests added or updated; doc comments and docs updated; manifest updated and `cargo xtask check-manifests` passes; `PROVIDERS.md` regenerated; no secrets in code or recordings. Issue forms: bug, provider request (provider name, docs URL, STT/TTS, free tier, languages), feature.
- [ ] **Step 4: Decision records**, each with Context, Decision, Consequences, taken from design sections 4 and 2 (anti-goals).
- [ ] **Step 5: Update `README.md`:** add links to `PROVIDERS.md`, `CONTRIBUTING.md`, `docs/design.md`; keep the design-stage status notice.
- [ ] **Step 6: Funding.** Do not add `.github/FUNDING.yml` in this milestone: it needs the owner's GitHub Sponsors and Buy Me a Coffee account names, which do not exist yet. Record it in `CHANGELOG.md` under "Planned".
- [ ] **Step 7: Commit.** `docs: contributing guide, community files and decision records`.

### Task 9: Continuous integration

**Files:**
- Create: `.github/workflows/ci.yml`, `.github/dependabot.yml`

**Interfaces:**
- Consumes: every command defined by Tasks 1 to 7.

Jobs, all triggered on `pull_request` and on push to `main`:

| Job | Runs on | Commands |
|---|---|---|
| `rust-checks` | ubuntu-latest | `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`; `cargo xtask check-manifests`; `cargo xtask gen-providers --check` |
| `msrv` | ubuntu-latest | `cargo check --workspace` on the `rust-version` toolchain |
| `deny` | ubuntu-latest | `cargo deny check` |
| `build` | matrix: ubuntu-latest, ubuntu-24.04-arm, macos-latest, macos-13, windows-latest | `cargo build --workspace --release`; `cargo test --workspace` |
| `web` | ubuntu-latest | in `web/`: `npm ci`; `npm run lint`; `npm run format:check`; `npm run typecheck`; `npm test`; `npm run build` |

Use a Rust cache action keyed on `Cargo.lock`. Set `permissions: contents: read` at workflow level. Dependabot: weekly for `cargo`, `npm` (directory `/web`) and `github-actions`.

- [ ] **Step 1: Write the workflow and Dependabot config.**
- [ ] **Step 2: Push a branch and open a pull request.** Expected: all jobs green.
- [ ] **Step 3: Prove the gates bite.** On a throwaway branch, in turn: add `let _ = Some(1).unwrap();` to `speakmux-core`; remove a doc comment from a public item; hand-edit `PROVIDERS.md`. Expected: `rust-checks` fails each time, with the clippy lint, the `missing_docs` error and the out-of-date message respectively. Delete the branch.
- [ ] **Step 4: Protect `main`** (owner's action in GitHub settings): require the five jobs and a pull request before merging.
- [ ] **Step 5: Commit and merge.** `ci: checks for Rust, manifests, licences, web and all targets`.

---

## Done when

- `main` is green on all five jobs on all five targets.
- `PROVIDERS.md` exists and is generated; hand-editing it fails CI.
- A contributor can read `CONTRIBUTING.md` and `docs/contributing/add-a-provider.md` and knows how a provider is tracked from `planned` to `done`.
- Nothing in the repository is a stub: every crate has only code that is used and tested.

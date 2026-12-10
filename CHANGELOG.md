# Changelog

All notable changes to this project are recorded in this file.

The format is based on [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Cargo workspace with the `speakmux-core`, `speakmux-providers`, `speakmux` and `xtask` crates,
  and a workspace lint policy: no `unwrap`, `expect`, `panic!`, `todo!()`, `unimplemented!()` or
  `dbg!` outside tests, and a doc comment on every public item.
- Provider manifest types, a parser and validation rules in `speakmux-core`.
- `cargo xtask check-manifests`, which checks every provider manifest and its tests.
- `cargo xtask gen-providers`, which generates `PROVIDERS.md` from the manifests, and
  `cargo xtask gen-providers --check`, which fails when `PROVIDERS.md` is out of date.
- A provider manifest template and the add-a-provider guide.
- A React and TypeScript skeleton in `web/` with lint, format check, type check and tests.
- Contributor documents: `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, issue forms, a
  pull request template and decision records in `docs/adr/`.
- Continuous integration on GitHub Actions: formatting, lints, tests, documentation, provider
  manifests, licences, the minimum supported Rust version, builds on five platforms and the web
  checks. Dependabot proposes weekly updates for Cargo, npm and the workflows.

### Planned

- A sponsor button (`.github/FUNDING.yml`), once the maintainer's sponsorship accounts exist.
- Moving to TypeScript 7, once typescript-eslint supports it.

[Unreleased]: https://github.com/parekh-akhil/speakmux/commits/main

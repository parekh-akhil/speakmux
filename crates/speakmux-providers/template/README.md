# Provider template

This folder is a starting point for a new provider. It is not a provider
itself: it sits outside `src/`, so the checker and `PROVIDERS.md` ignore it.

It holds one file to copy, `provider.toml`, the manifest. Every capability in
it starts as `planned`.

To add a provider:

1. Copy this folder to `crates/speakmux-providers/src/<id>/` and delete this
   README from the copy. `<id>` is the provider's id, a snake_case Rust
   identifier.
2. Follow the guide at
   [`docs/contributing/add-a-provider.md`](../../../docs/contributing/add-a-provider.md).
   It covers the manifest, the code, the live tests, the recordings, the
   `provider_conformance!` call and the documentation page.

The template has no Rust files. The guide shows the few lines a provider
needs, and [`src/groq/`](../src/groq/) is a complete example to read.

You need your own account with the provider to run its live tests. Never
commit a key.

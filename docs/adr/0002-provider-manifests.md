# 0002. Provider manifests checked by CI

## Status

Accepted, 2026-12-10.

## Context

speakmux supports many speech providers, and each supports a different set of
features. Contributors and users need to know, for each provider, what works,
what is partly done and what is still to do. That record must stay true as the
code changes. The design considered three ways to track it:

| Option | For | Against |
| --- | --- | --- |
| A manifest per provider, checked by CI | Cannot drift from the code. Generates the public status table and dashboard badges. | A day or two of tooling. |
| A hand-written checklist | No tooling. | Drifts silently. |
| GitHub issues only | Good for discussion. | Not versioned with the code, and not checkable. |

## Decision

Each provider has a `provider.toml` manifest in its folder. It records the
provider's identity, a status for every capability (`done`, `partial`,
`planned` or `unsupported`) with a note when the status is not `done`, and the
limits, languages, formats and prices of each model. `cargo xtask
check-manifests` checks the manifests, and `cargo xtask gen-providers`
generates `PROVIDERS.md` from them. CI fails if the committed `PROVIDERS.md` is
out of date.

A capability is marked `done` only after a live smoke test and an end-to-end
test pass against the real provider. Recorded-response tests alone leave it at
`partial`. Each provider also gets one GitHub tracking issue for discussion.

## Consequences

- The public status table is generated from the manifests, so it cannot claim
  more than the manifests say.
- Adding a provider means writing a manifest as well as code. A manifest on its
  own is a valid first contribution.
- The checker and the manifest schema are code that the project must maintain.
- The rules the checker enforces today, and the ones reviewers still check by
  hand, are listed in
  [the add-a-provider guide](../contributing/add-a-provider.md).

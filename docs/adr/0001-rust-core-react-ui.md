# 0001. Rust core and React dashboard

## Status

Accepted, 2026-12-10. The choice was made by the project owner.

## Context

speakmux needs a gateway service, a dashboard and a playground. The owner built
an earlier private speech service in Python, and that code could be reused. The
design considered four ways to build the core:

| Option | For | Against |
| --- | --- | --- |
| Python, grown from the earlier private speech service | Reuses working code and tests. Local models are native. | Heavy install, large image, no single binary. |
| TypeScript | Installs with `npx`. One language with the UI. | Full rewrite. Local models need a sidecar. |
| Go | Single binary. | Full rewrite. Local models need a sidecar. |
| Rust core with a React UI | Single small binary with the UI embedded. Low memory. Local models link in through sherpa-onnx. | Full rewrite. A smaller pool of contributors for adapters. |

## Decision

The core is written in Rust. The dashboard and playground are written in React
with TypeScript, in `web/`, and are embedded in the Rust binary.

## Consequences

- One small binary per platform, with the dashboard inside it, and low memory
  use.
- Local speech engines can be linked into the binary through sherpa-onnx.
- The project is a full rewrite. It does not reuse the earlier Python service.
- The pool of contributors for adapters is smaller than it would be in Python
  or TypeScript. The design offsets this with a template adapter and a shared
  test suite, which are planned.
- The core and the dashboard use different toolchains. See
  [CONTRIBUTING.md](../../CONTRIBUTING.md) for how each is checked.

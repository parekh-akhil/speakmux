# 0016. Speech models on this computer

## Status

Accepted, 2026-12-25. The owner took the suggested answers of the
[milestone 7 plan](../plans/2026-12-25-m7-local-engines.md). Part 1, the library in the build, and
Part 2, the models and their downloads, are built; the process of their own comes with Part 3.

## Context

speakmux should write speech down and speak with no provider account and no network. The design chose
sherpa-onnx, one Apache-2.0 library for both, and named Whisper and Kokoro as its models. When they were
tried on 2026-12-24 on the maintainer's clips, Whisper wrote no usable Gujarati and Kokoro left out names it
did not know. The library is C++, comes ready-made for each system from its makers' release page, and its Rust
crate downloads it while building without comparing a checksum.

## Decision

### 1. The makers' ready-made library, with our checksum

One exact version. `cargo xtask local-engine` downloads the library for the computer it runs on and compares it
with a SHA-256 in this repository; `.cargo/config.toml` makes the crate's build script use that file, and
without it the build fails instead of downloading. It is the one dependency that does not come from crates.io.
Building it from source in our CI was the other way: nothing ready-made to trust, but a C++ toolchain and a long
build on each of five systems.

### 2. A feature, off in a build from source and on in a release

`local-speech` of the program. A contributor who works on a cloud provider downloads nothing. On Windows every
build uses the static C runtime, because the library does and one program cannot hold both.

### 3. Five models

Whisper large-v3-turbo and base; Omnilingual 1B and 300M, for Hindi and Gujarati; Supertonic 3 for speech in
English and Hindi. No Kokoro, and no Gujarati speech: the voices there are may not be used commercially or need
GPL code.

Added on 2026-12-31: Parakeet v3 by NVIDIA, for quick speech to text in 25 languages of Europe. The same library
runs it.

### 4. A model is downloaded only when its owner asks

They see its size and licence first and say yes to it. A request for a model that is not there is refused, so a
route goes on; it never waits for a download.

### 5. The models run in a process of their own

The library ends its process over some damaged files and some clips. The gateway therefore starts the same
program a second time to run the models. When that process ends, one request fails.

## Consequences

- The program grows by about 32 MB, and on Linux needs glibc 2.34 and the C++ library of GCC 12 or later.
- `deny.toml` allows three more permissive licences, `CDLA-Permissive-2.0`, `bzip2-1.0.6` and `MIT-0`, each
  for the one package that has it. Only the one with `bzip2-1.0.6`, which unpacks the models, is in the
  program.
- A new version of the library means new checksums, so Dependabot's pull request for it fails until someone
  writes them.
- A process of its own costs a little time for each request and a copy of the audio, and gives back all memory
  when the models are let go.

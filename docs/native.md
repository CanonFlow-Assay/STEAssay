# Native STEAssay

The Rust CLI and WebAssembly editor share a markup parser and the project-owned
rule catalogue. The editor displays source ranges and accepts individual
replacements supplied by the vocabulary. The CLI observes a declared file
scope, runs required commands for verification, and publishes evidence.

## Scope and evidence

- Project policy version 2 supplies the glossary, vocabulary, globs, and
  exact command vectors. The native glob matcher supports literal paths,
  bracket classes, brace alternatives and globstars. Extended patterns and
  globs outside the project root yield incomplete evidence.
- Verification re-reads the effective sources and configuration after required
  commands. A command's captured output or execution time is bounded. Unix
  process groups and Windows job objects own the launched process tree.
- Receipt schema version 3 records the compiler, target, analysis depth, policy
  and source digests, findings, and required command evidence. Each command's
  output digest binds stdout and stderr independently. The receipt is the last
  artifact published.
- The browser runs structural observations only. It renders Markdown as text
  and applies only a configured term replacement at an observed range.

## Qualification

```sh
cargo +1.98.1 test --manifest-path native/Cargo.toml --workspace --locked
cargo +1.98.1 build --manifest-path native/Cargo.toml --locked
npm run build
node scripts/qualify-ste-native.mjs
```

The parity runner compares both implementations on the existing rule fixtures.
It compares verdicts, source identity, scope, findings, and fingerprints.
The native tests exercise command execution, scope freshness, and artifact
publication. The npm package and classic editor retain their existing entry
points.

## Design sources

- STE-Code demonstrates the value of repeatable acceptance cases for software
  writing rules. STEAssay uses its own project fixtures to measure parity
  across the existing rule catalogue. [STE-Code](https://github.com/NikolaRHristov/STE-Code)
- Vale shows how markup-aware checks can focus on prose. STEAssay retains
  its documented Markdown scope and project vocabulary.
  [Vale](https://github.com/vale-cli/vale)
- Harper demonstrates that a Rust text engine can run offline. The native
  verifier and browser preview share a compiled engine.
  [Harper](https://github.com/Automattic/harper)
- CTkTextbox demonstrates editing with text tags. The browser version uses a
  native textarea, visible range marks, and keyboard-operable findings.
  [CTkTextbox](https://customtkinter.tomschimansky.com/documentation/widgets/textbox/)

The bundled examples contain project-owned terms. The source for the external
standard is the [official ASD-STE100 download page](https://www.asd-ste100.org/STE_downloads.html).

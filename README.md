# STEAssay

STEAssay is a deterministic verifier for the mechanically decidable portion of a project-owned controlled technical-writing policy. It scans Markdown only. It complements the [ASD-STE100 skill](https://github.com/danyuchn/asd-ste100-skill): the skill helps an author or agent write; STEAssay checks explicit, observable conditions after text has been written.

Its governing law is:

> authority ≤ evidence ≤ observed scope

It reports only `Pass`, `Fail`, `Inconclusive`, or `ToolFailure`. A `Pass` means only that this pinned tool, configuration, supplied glossary and vocabulary, requested Markdown scope, and configured command evidence observed no blocking violation. It does not prove ASD-STE100 compliance, text quality, safety, correctness, translation quality, or absence of ambiguity.

## Native Rust

Download the standalone executable for Windows, macOS, or Linux from the
[releases](https://github.com/CanonFlow-Assay/STEAssay/releases). The executable
runs with project-owned Markdown and JSON inputs. It requires no npm install.

```sh
ste-assay doctor path/to/project
ste-assay scan path/to/project
ste-assay verify path/to/project --json
ste-assay explain STE-S08
```

Build from source with Rust 1.98.1.

```sh
cargo +1.98.1 build --manifest-path native/Cargo.toml --release --locked
native/target/release/ste-assay verify native/example
```

The native verifier accepts the existing version 2 project policy, glossary,
and vocabulary. The nine existing rule identifiers and reviewed baselines are
supported. The receipt uses schema version 3 and records the Rust compiler and
native target. On Windows, required-command entries select native executables.
See [native verification and design sources](docs/native.md) for the supported
scope and independent evidence.

## Commands

```text
ste-assay doctor <path>
ste-assay scan <path>
ste-assay verify <path>
ste-assay explain <rule-id>
```

`doctor` checks toolchain/configuration readiness and makes no compliance claim. `scan` performs static Markdown observation; if policy requires commands, they are explicitly `NotRun` and the result is non-authoritative. `verify` runs each configured executable and literal argument vector without a shell, recording the executable, arguments, status, exit code, and output digest. Policy is still trusted process-execution input and must be reviewed before `verify` is run. Every command produces a readable terminal report plus canonical JSON and SARIF in `<path>/.ste-assay/`.

Verification re-observes Markdown membership/content and policy, glossary and vocabulary bytes after required commands. Changed or unavailable inputs produce `Inconclusive` with the original observations retained. A scope with no observed Markdown cannot pass. Malformed UTF-8 in Markdown, policy, glossary or vocabulary remains incomplete evidence; replacement decoding cannot grant Pass. Required commands are bounded to 60 seconds and 1,048,576 collected output characters; exceeding either bound produces `Unavailable` command evidence. On POSIX the launched process group is terminated when collection ends. This is a local process control, not a hostile-process sandbox or proof of every dependency a command reads.

Artifact writes reject redirected directories, symlink/hardlink files and overlap with observed input paths. Both outputs are staged before publication; the receipt is published last as the completion marker. A write failure makes the CLI report `ToolFailure` and exit 2. These checks assume a trusted local filesystem without concurrent path replacement; receipts are local integrity records, not signed attestations.

Publication also requires the original target kind and original root filesystem identity captured before commands. A command that moves or replaces its target cannot redirect the result into a parent or replacement directory. This context is held on the in-memory analysis result; the canonical wire receipt is unchanged. `writeArtifacts` consumes the corresponding result returned by `execute`.

The local document lifecycle example runs against an independently installed archive:

```sh
npm run verify
node scripts/try-document-lifecycle.mjs /absolute/fresh/evidence-directory
```

Use a fresh directory outside this clean committed producer checkout and the pinned Node/npm versions. The example installs the local archive offline without scripts, freezes four original writing requirements/tests, retains a real failed acceptance test for a newly supplied banned project term, changes only the consumer vocabulary, and reruns all five cases. A genuinely failed baseline remains `ContextRequired`. Raw verifier receipts retain each document's own Pass/Fail; the example's test result measures the stated project policy, not certification. Requirements and the named request are in `playground/document-lifecycle/contract.json`. This is a bounded executable reference, not a general intake SDK.

## Quick start

```bash
npm ci
npm run build
node dist/src/cli.js verify examples/minimal
```

See [examples/minimal](examples/minimal) for a complete local policy, glossary, and vocabulary. The vocabulary is supplied by the project; STEAssay ships no ASD-STE100 dictionary, avoid list, or standard text.

`policy.version` is `2`. Each `requiredCommands` item is a non-empty JSON
array: the first string is the executable and later strings are literal
arguments. For example, `["npm", "run", "test"]` runs exactly that process
vector. Shell strings, quoting, chaining, redirection, and expansion are not
accepted. Version 1 policies are rejected without execution; see the
[M3 command-boundary design](docs/m3-required-commands.md) for migration and
trust limits.

## Playground

[Open the native playground](https://canonflow-assay.github.io/STEAssay/). Edit
Markdown and review highlighted source spans. Select a finding to jump to its
text. A suggested replacement comes from the project vocabulary and applies
only to the selected occurrence. The WebAssembly preview uses the native
parser and rule engine. Markdown and project data stay in the browser.

The [classic playground](https://canonflow-assay.github.io/STEAssay/classic/)
provides the original workbench and writing investigation workflow. Both pages
are browser previews. Run `ste-assay verify` for a project receipt with required
command evidence.

The dark workbench keeps Markdown and project-owned policy inputs beside severity-grouped preview findings. Its Markdown → Policy → Findings assurance stack is decorative orientation only: browser results remain local previews, never verification evidence.

The playground can apply only configured deprecated-term and terminology replacements. It never guesses corrections for sentence length, headings, passive voice, or requirement language, and its preview does not certify ASD-STE100 compliance.

Bundled demonstration specimens include compliant and offender guides, abbreviation and requirement examples, terminology migration, sentence-length policy comparison, and Unicode term boundaries. Each specimen identifies its expected local preview result and carries the source note “Bundled demonstration specimen. Not an external compliance claim.” User edits remain local to the browser; **Reset to example policy** restores the selected bundled specimen. The simple punctuation tokenizer has known sentence-boundary limits for abbreviations, URLs, versions, and decimals.

## What it checks

Blocking rules are deterministic syntax or configured-data checks: sentence word count, empty headings, undeclared uppercase abbreviations, configured banned terms, and configured deprecated terms. Passive-voice, multiple imperative actions, modal use, and terminology preference checks are advisory only. See [the rule catalogue](docs/rule-catalog.md).

## Profiles

`new` treats every observed blocking finding as new. `converge` keeps a reviewed fingerprint baseline visible in the receipt; only an observed blocking finding not in that baseline fails. A baseline never erases a finding. See [scope and profiles](docs/scope-and-profiles.md).

## Boundaries

STEAssay is not an LLM, authoring tool, rewrite engine, editor extension, CI service, ASD-STE100 implementation, or a source of protected vocabulary. It neither distributes nor infers an ASD-approved dictionary. See [licensing boundary](docs/licensing-boundary.md) and [philosophy](docs/philosophy.md).

## Development

Node `20.20.2` and npm `10.8.2` are pinned for authoring and CI.

```bash
npm ci
npm run format:check
npm run lint
npm run typecheck
npm test
npm run build
```

Licensed under [Apache-2.0](LICENSE).

## Writing investigation workflow

The [review playground](docs/playground-investigations.md) re-analyzes configured corrections, retains remaining findings and selects bounded offline review advice. Try `npm run playground:investigate`. Preview observations remain separate from CLI verification.
The [phase-1 playground convergence note](docs/PLAYGROUND-CONVERGENCE.md) records
the next preview-boundary candidate without changing CLI authority.

## Estate evidence

Use Node `20.20.2` and npm `10.8.2` for estate source tests. Retain
independent archive lifecycle evidence and Playwright results when making
claims about those workflows.

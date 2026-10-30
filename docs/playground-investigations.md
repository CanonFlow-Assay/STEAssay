# Writing review and investigation playground

The browser editor now re-analyzes the configured terminology correction as a separate candidate. It shows original observations, remaining observations and a deterministic next review step. Original findings stay visible. Manual meaning/requirements review is still necessary after a clear preview.

```sh
npm run playground:investigate
# Retain a fresh report:
npm run build
node scripts/try-investigations.mjs artifacts/investigations/<fresh-name>.json
```

The command executes all eight bundled document specimens using the same pure analyzer as the browser, checks their registered findings, hashes authored source/input/policy and retains before/after observations. These are executed document fault specimens, not mutation tests of the analyzer implementation and not authoritative CLI verification receipts.

`WritingReview` and `WritingInvestigation` are separate from the verifier model. Empty input requires context; remaining blocking/advisory findings select a manual review instruction; a clear preview requests author review. Selection rejects a changed document/policy or a missing/invalid local budget. Advice cannot execute commands, waive a rule or grant Pass. A caller is responsible for enforcing a cumulative budget; the pure selector does not maintain mutable global counters.

Browser source and data stay local. Existing `verify`, receipt, profile and rule admission meanings are unchanged. This feature neither distributes protected vocabulary nor certifies ASD-STE100 compliance.

The build emits a manifest binding authored inputs to the actual browser/Node JavaScript artifacts. The CLI preflight rejects changed source or compiled bytes until a fresh build. Local qualification passed on the exact Node `20.20.2` / npm `10.8.2` pins, with 52 tests and no skipped cases; installed system defaults were preserved.

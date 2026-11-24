# Playground convergence — phase 1

The browser playground already separates local preview from CLI verification,
keeps user text/policy in the browser and restricts corrections to configured
terms. The CLI's reviewed command vectors and receipts remain the only applicable
authority boundary.

The next safe increment is stronger preview-input validation for bundled versus
user-supplied policy data, returning explicit local incompleteness rather than
guessing repairs. Retain browser and CLI tests. Do not run commands in the
browser, present preview as an ASD-STE100 or release decision, or introduce an
application rules DSL that competes with the reviewed policy format.

## Phase 2 specimen (`validatePreviewPolicyInput`)

Build and run the STE preview policy validation and freshness suite:

```sh
npm test
```

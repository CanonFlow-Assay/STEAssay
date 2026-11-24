import assert from "node:assert/strict";
import test from "node:test";
import {
  reviewWriting,
  selectWritingInvestigation,
  validatePreviewPolicyInput,
} from "../playground/investigation.js";
import {
  matchingPolicy,
  offenderSample,
  compliantSample,
  getBundledExample,
  policyForExample,
} from "../playground/samples.js";

test("safe terms are reanalyzed and manual findings remain visible", () => {
  const review = reviewWriting(offenderSample, matchingPolicy());
  assert.equal(review.authority, "non-authoritative-preview");
  assert.equal(review.before.blockingCount, 4);
  assert.equal(review.after.blockingCount, 3);
  assert.equal(
    review.after.findings.some(
      (f) => f.ruleId === "STE-S08" || f.ruleId === "STE-S10",
    ),
    false,
  );
  assert.equal(
    review.after.findings.some((f) => f.ruleId === "STE-S01"),
    true,
  );
  assert.equal(review.next.kind, "ReviewFinding");
  assert.match(offenderSample, /whitelist/u);
});
test("a clean preview asks for author review and never grants verification", () => {
  const review = reviewWriting(compliantSample, matchingPolicy());
  assert.equal(review.next.kind, "AuthorReview");
  assert.equal("verdict" in review, false);
});
test("empty input needs context rather than clean-document authority", () => {
  assert.equal(
    reviewWriting(" ", matchingPolicy()).next.kind,
    "ContextRequired",
  );
});
test("document changes, policy changes and invalid budgets prevent selection", () => {
  const policy = matchingPolicy();
  const review = reviewWriting(offenderSample, policy);
  assert.equal(
    selectWritingInvestigation(review, offenderSample + "edit", policy, 1).kind,
    "ContextRequired",
  );
  assert.equal(
    selectWritingInvestigation(
      review,
      offenderSample,
      { ...policy, maxWords: 10 },
      1,
    ).kind,
    "ContextRequired",
  );
  for (const budget of [0, -1, NaN, Infinity, 1.5])
    assert.equal(
      selectWritingInvestigation(review, offenderSample, policy, budget).kind,
      "ContextRequired",
    );
  assert.deepEqual(
    selectWritingInvestigation(review, offenderSample, policy, 1),
    review.next,
  );
});
test("terminology-only changes resolve observed rules but retain author review", () => {
  const example = getBundledExample("terminology-migration");
  assert.ok(example);
  const review = reviewWriting(example.markdown, policyForExample(example));
  assert.equal(review.before.findings.length, 2);
  assert.equal(review.after.findings.length, 0);
  assert.equal(review.next.kind, "AuthorReview");
});
test("review is repeatable and does not mutate policy", () => {
  const policy = matchingPolicy();
  const before = JSON.stringify(policy);
  assert.deepEqual(
    reviewWriting(offenderSample, policy),
    reviewWriting(offenderSample, policy),
  );
  assert.equal(JSON.stringify(policy), before);
});

test("user-supplied policy validation returns explicit ContextRequired incompleteness rather than guessing repairs", () => {
  const valid = validatePreviewPolicyInput(matchingPolicy());
  assert.equal(valid.kind, "PolicyAccepted");

  for (const invalid of [
    null,
    [],
    { ...matchingPolicy(), maxWords: 0 },
    { ...matchingPolicy(), maxWords: 12.5 },
    { ...matchingPolicy(), glossary: null },
    {
      ...matchingPolicy(),
      vocabulary: {
        ...matchingPolicy().vocabulary,
        bannedTerms: "not-an-array",
      },
    },
  ]) {
    const result = validatePreviewPolicyInput(invalid);
    assert.equal(result.kind, "PolicyRejected");
    if (result.kind === "PolicyRejected") {
      assert.equal(result.next.kind, "ContextRequired");
    }
  }

  let getterReads = 0;
  const withGetter = { ...matchingPolicy() };
  Object.defineProperty(withGetter, "maxWords", {
    get() {
      getterReads += 1;
      return 20;
    },
    enumerable: true,
  });
  const getterResult = validatePreviewPolicyInput(withGetter);
  assert.equal(getterResult.kind, "PolicyRejected");
  assert.equal(getterReads, 0);
});

test("investigation runner refuses stale source and changed compiled code", async () => {
  const { cp, mkdtemp, mkdir, writeFile, rm } = await import(
    "node:fs/promises"
  );
  const { tmpdir } = await import("node:os");
  const { join, dirname } = await import("node:path");
  const { spawnSync } = await import("node:child_process");
  const { readFile } = await import("node:fs/promises");
  const temporary = await mkdtemp(join(tmpdir(), "ste-build-freshness-"));
  try {
    await cp("dist/playground", join(temporary, "dist/playground"), {
      recursive: true,
    });
    const manifest = JSON.parse(
      await readFile("dist/playground/build-manifest.json", "utf8"),
    ) as { source: Record<string, string> };
    for (const file of Object.keys(manifest.source)) {
      await mkdir(dirname(join(temporary, file)), { recursive: true });
      await cp(file, join(temporary, file));
    }
    const run = () =>
      spawnSync(process.execPath, ["scripts/try-investigations.mjs"], {
        cwd: temporary,
        encoding: "utf8",
        timeout: 10000,
      });
    assert.equal(run().status, 0);
    const source = join(temporary, "playground/investigation.ts");
    const original = await readFile(source, "utf8");
    await writeFile(source, original + "\n// changed source\n");
    const stale = run();
    assert.equal(stale.status, 1);
    assert.match(stale.stderr, /Stale source/u);
    await writeFile(source, original);
    const compiled = join(temporary, "dist/playground/investigation.js");
    await writeFile(
      compiled,
      (await readFile(compiled, "utf8")) + "\n// changed compiled code\n",
    );
    const changed = run();
    assert.equal(changed.status, 1);
    assert.match(changed.stderr, /Changed compiled artifact/u);
  } finally {
    await rm(temporary, { recursive: true, force: true });
  }
});

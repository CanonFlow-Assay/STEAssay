import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile, mkdir, writeFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import {
  reviewWriting,
  selectWritingInvestigation,
} from "../dist/playground/investigation.js";
import {
  bundledExamples,
  policyForExample,
} from "../dist/playground/samples.js";

const hash = (value) => createHash("sha256").update(value).digest("hex");
const build = JSON.parse(
  await readFile("dist/playground/build-manifest.json", "utf8"),
);
assert.equal(build.schema, "ste-playground-build/0.1");
for (const [file, expected] of Object.entries(build.source))
  assert.equal(
    hash(await readFile(file)),
    expected,
    "Stale source: rebuild before investigating " + file,
  );
for (const [file, expected] of Object.entries(build.compiled))
  assert.equal(
    hash(await readFile(resolve("dist/playground", file))),
    expected,
    "Changed compiled artifact: " + file,
  );
const results = bundledExamples.map((example) => {
  const policy = policyForExample(example);
  const review = reviewWriting(example.markdown, policy);
  assert.deepEqual(
    review.before.findings.map((f) => f.ruleId).sort(),
    [...example.expected.ruleIds].sort(),
    example.id,
  );
  assert.equal(
    selectWritingInvestigation(review, example.markdown + "changed", policy, 1)
      .kind,
    "ContextRequired",
  );
  assert.equal(
    selectWritingInvestigation(review, example.markdown, policy, 0).kind,
    "ContextRequired",
  );
  return {
    specimen: example.id,
    requirement:
      "Retain every finding; only configured term replacements may change text.",
    sourceNote: example.sourceNote,
    inputSha256: hash(example.markdown),
    policySha256: hash(JSON.stringify(policy)),
    before: review.before,
    after: review.after,
    next: review.next,
  };
});
const inputs = [
  "playground/investigation.ts",
  "playground/preview.ts",
  "playground/samples.ts",
  "src/core/analyzer.ts",
  "src/rules.ts",
  "scripts/try-investigations.mjs",
];
const source = Object.fromEntries(
  await Promise.all(
    inputs.map(async (file) => [file, hash(await readFile(file))]),
  ),
);
const report = {
  schema: "steassay-playground-investigation/0.1",
  authority: "non-authoritative-preview",
  toolchain: {
    node: process.version,
    pinnedNode: "20.20.2",
    matchesPin: process.version === "v20.20.2",
  },
  source,
  buildManifestSha256: hash(
    await readFile("dist/playground/build-manifest.json"),
  ),
  compiled: build.compiled,
  results,
  checkCompletion: "Completed",
  limits: [
    "Executed document fault specimens, not analyzer mutation testing.",
    "No ASD-STE100 or semantic correctness claim.",
    "No CLI verification receipt is produced.",
  ],
};
if (process.argv[2]) {
  const output = resolve(process.argv[2]);
  await mkdir(dirname(output), { recursive: true });
  await writeFile(output, JSON.stringify(report, null, 2) + "\n", {
    flag: "wx",
  });
}
console.log(JSON.stringify(report, null, 2));

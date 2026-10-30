import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync, spawnSync } from "node:child_process";
import {
  cp,
  lstat,
  mkdir,
  readFile,
  realpath,
  writeFile,
} from "node:fs/promises";
import { dirname, isAbsolute, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const output = resolve(process.argv[2] ?? "");
assert.ok(
  process.argv.length === 3,
  "Usage: node scripts/try-document-lifecycle.mjs <fresh-output>",
);
const sha = (value) => createHash("sha256").update(value).digest("hex");
const json = async (path) => JSON.parse(await readFile(path, "utf8"));
const save = async (path, value) =>
  writeFile(path, JSON.stringify(value, null, 2) + "\n");
const run = async (argv, cwd, log) => {
  const result = spawnSync(argv[0], argv.slice(1), {
    cwd,
    timeout: 120_000,
    maxBuffer: 4_194_304,
    stdio: ["ignore", "pipe", "pipe"],
  });
  await writeFile(log, result.stdout ?? Buffer.alloc(0));
  await writeFile(`${log}.stderr`, result.stderr ?? Buffer.alloc(0));
  await save(`${log}.execution.json`, {
    argv,
    exitCode: result.status,
    signal: result.signal,
    error: result.error?.message ?? null,
  });
  assert.equal(result.error, undefined);
  assert.equal(result.status, 0, `Command failed; inspect ${log}`);
};
const producer = async () => {
  const files = execFileSync("git", ["ls-files", "-z"], {
    cwd: root,
    encoding: "utf8",
  })
    .split("\0")
    .filter(Boolean)
    .sort();
  const hashes = {};
  for (const file of files)
    hashes[file] = sha(await readFile(resolve(root, file)));
  return hashes;
};
assert.equal(
  execFileSync("git", ["status", "--porcelain"], {
    cwd: root,
    encoding: "utf8",
  }).trim(),
  "",
  "Committed clean producer required",
);
const info = await json(resolve(root, "package.json"));
assert.equal(process.versions.node, info.engines.node);
assert.equal(
  execFileSync("npm", ["--version"], { encoding: "utf8" }).trim(),
  info.engines.npm,
);
assert.ok(
  relative(root, output).startsWith(`..${sep}`) ||
    isAbsolute(relative(root, output)),
  "Use evidence outside the producer worktree",
);
await mkdir(output);
const before = await producer();
const sourceCommit = execFileSync("git", ["rev-parse", "HEAD"], {
  cwd: root,
  encoding: "utf8",
}).trim();
const contract = await json(
  resolve(root, "playground/document-lifecycle/contract.json"),
);
await save(resolve(output, "frozen-contract.json"), contract);
await save(resolve(output, "producer-source.json"), before);
const compiler = await json(
  resolve(root, "node_modules/typescript/package.json"),
);
assert.equal(compiler.version, info.devDependencies.typescript);
const compilerSha256 = sha(
  await readFile(resolve(root, "node_modules/typescript/lib/typescript.js")),
);
await run(["npm", "run", "build"], root, resolve(output, "build.log"));
await run(
  ["npm", "pack", "--ignore-scripts", "--json", "--pack-destination", output],
  root,
  resolve(output, "pack.log"),
);
const packed = await json(resolve(output, "pack.log"));
assert.equal(packed.length, 1);
const archive = resolve(output, packed[0].filename),
  archiveDigest = sha(await readFile(archive));
const consumer = resolve(output, "consumer");
await mkdir(consumer);
await save(resolve(consumer, "package.json"), {
  name: "ste-isolated-document-consumer",
  private: true,
  type: "module",
  dependencies: { "ste-assay": `file:${archive}` },
});
await run(
  [
    "npm",
    "install",
    "--offline",
    "--ignore-scripts",
    "--no-audit",
    "--no-fund",
  ],
  consumer,
  resolve(output, "install.log"),
);
const installed = resolve(consumer, "node_modules/ste-assay");
assert.equal((await lstat(installed)).isSymbolicLink(), false);
assert.equal(await realpath(installed), installed);
assert.equal(
  sha(await readFile(resolve(installed, "dist/src/evidence.js"))),
  sha(await readFile(resolve(root, "dist/src/evidence.js"))),
);
const { execute, writeArtifacts } = await import(
  pathToFileURL(resolve(installed, "dist/src/evidence.js")).href
);
const oldVocabulary = await json(
  resolve(root, "tests/fixtures/good/vocabulary.json"),
);
const newVocabulary = {
  ...oldVocabulary,
  bannedTerms: [
    ...oldVocabulary.bannedTerms,
    contract.changeRequest.addedBannedTerm,
  ],
};
assert.deepEqual(newVocabulary.deprecatedTerms, oldVocabulary.deprecatedTerms);
const baselinePolicy = await json(
  resolve(root, "tests/fixtures/good/.steassay.json"),
);
const fixtures = {};
for (const name of ["baseline", "red", "green", "broken-baseline"]) {
  const project = resolve(consumer, name);
  await cp(resolve(root, "tests/fixtures/good"), project, { recursive: true });
  const policy = {
    ...baselinePolicy,
    requiredCommands: [[process.execPath, "--version"]],
  };
  if (name === "broken-baseline")
    policy.requiredCommands = [[process.execPath, "-e", "process.exit(1)"]];
  await save(resolve(project, ".steassay.json"), policy);
  await save(
    resolve(project, "vocabulary.json"),
    name === "green" ? newVocabulary : oldVocabulary,
  );
  fixtures[name] = project;
}
const assess = async (name, tests) => {
  const results = [];
  for (const specimen of tests) {
    const project = fixtures[name];
    await writeFile(resolve(project, "docs/guide.md"), specimen.markdown);
    const result = await execute("verify", project);
    await writeArtifacts(project, result);
    const rules = [
      ...new Set(
        result.receipt.findings
          .filter((f) => f.severity === "blocking")
          .map((f) => f.ruleId),
      ),
    ].sort();
    const matched =
      result.receipt.verdict === specimen.verdict &&
      JSON.stringify(rules) === JSON.stringify([...specimen.rules].sort());
    results.push({
      id: specimen.id,
      passed: matched,
      observedVerdict: result.receipt.verdict,
      observedRules: rules,
      receipt: result.receipt,
    });
  }
  const record = {
    name,
    passed: results.filter((x) => x.passed).length,
    failed: results.filter((x) => !x.passed).length,
    tests: results,
  };
  await save(resolve(output, `${name}.json`), record);
  return record;
};
const baseline = await assess("baseline", contract.originalTests);
assert.equal(baseline.failed, 0);
assert.equal(baseline.passed, 4);
const tests = [...contract.originalTests, contract.changeRequest.acceptance];
const red = await assess("red", tests);
assert.equal(red.failed, 1);
assert.equal(red.tests.at(-1).id, "new-project-term");
assert.equal(red.tests.at(-1).passed, false);
const green = await assess("green", tests);
assert.equal(green.failed, 0);
assert.equal(green.passed, 5);
assert.deepEqual(
  green.tests.slice(0, 4).map((t) => t.id),
  baseline.tests.map((t) => t.id),
);
const broken = await assess("broken-baseline", contract.originalTests);
assert.ok(broken.failed > 0);
assert.ok(
  broken.tests.every(
    (t) => !t.receipt.authoritative && t.receipt.verdict === "Inconclusive",
  ),
);
const after = await producer();
assert.deepEqual(after, before);
assert.equal(sha(await readFile(archive)), archiveDigest);
const artifacts = {};
for (const name of [
  "baseline.json",
  "red.json",
  "green.json",
  "broken-baseline.json",
  "frozen-contract.json",
  "producer-source.json",
  "pack.log",
  "pack.log.stderr",
  "pack.log.execution.json",
  "install.log",
  "install.log.stderr",
  "install.log.execution.json",
  "build.log",
  "build.log.stderr",
  "build.log.execution.json",
])
  artifacts[name] = sha(await readFile(resolve(output, name)));
await save(resolve(output, "run.json"), {
  schema: "ste-document-lifecycle/0.1",
  completed: true,
  sourceCommit,
  sourceUnchanged: true,
  runtime: {
    node: process.versions.node,
    nodeBinarySha256: sha(await readFile(process.execPath)),
    npm: info.engines.npm,
    compiler: compiler.version,
    compilerSha256,
  },
  archive: { path: archive, sha256: archiveDigest },
  baseline: { passed: baseline.passed, failed: baseline.failed },
  red: { passed: red.passed, failed: red.failed },
  green: { passed: green.passed, failed: green.failed },
  failedBaseline: {
    state: "ContextRequired",
    testsFailed: broken.failed,
    investigationEligible: false,
  },
  originalMinimaRetained: true,
  artifacts,
  authority:
    "Bounded supplied-vocabulary application acceptance; underlying raw verifier verdicts retained.",
  limitations: [
    "Trusted reviewed local fixture, not arbitrary project intake or independent execution attestation.",
    "No protected dictionary, new rule, model provider, remote service or certification.",
  ],
});
console.log(
  JSON.stringify({
    baseline: [baseline.passed, baseline.failed],
    red: [red.passed, red.failed],
    green: [green.passed, green.failed],
    failedBaseline: "ContextRequired",
  }),
);

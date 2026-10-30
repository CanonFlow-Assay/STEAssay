import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  cp,
  link,
  mkdir,
  mkdtemp,
  readFile,
  rm,
  symlink,
  writeFile,
} from "node:fs/promises";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import test from "node:test";
import { execute, writeArtifacts } from "../src/evidence.js";

const withProject = async (
  action: (root: string) => Promise<void>,
): Promise<void> => {
  const root = await mkdtemp(resolve(tmpdir(), "ste-freshness-"));
  try {
    await cp(resolve("tests/fixtures/good"), root, { recursive: true });
    await action(root);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
};
const configure = async (
  root: string,
  changes: Record<string, unknown>,
): Promise<void> => {
  const path = resolve(root, ".steassay.json");
  const policy = JSON.parse(await readFile(path, "utf8")) as Record<
    string,
    unknown
  >;
  await writeFile(path, JSON.stringify({ ...policy, ...changes }));
};
const mutator = (body: string): string[][] => [[process.execPath, "-e", body]];

for (const [name, body] of [
  [
    "Markdown content",
    "require('node:fs').writeFileSync('docs/guide.md', '# Changed\\nChanged.\\n')",
  ],
  [
    "scope membership",
    "require('node:fs').writeFileSync('docs/added.md', '# Added\\nAdded.\\n')",
  ],
  [
    "policy",
    "const f=require('node:fs'); f.appendFileSync('.steassay.json','\\n')",
  ],
  ["glossary", "require('node:fs').appendFileSync('glossary.json','\\n')"],
  ["vocabulary", "require('node:fs').appendFileSync('vocabulary.json','\\n')"],
  ["input availability", "require('node:fs').unlinkSync('docs/guide.md')"],
] as const) {
  test(`verify refuses a stale Pass after required command changes ${name}`, async () =>
    withProject(async (root) => {
      await configure(root, { requiredCommands: mutator(body) });
      const result = await execute("verify", root);
      assert.equal(result.receipt.requiredCommands[0].status, "Passed");
      assert.equal(result.receipt.verdict, "Inconclusive");
      assert.equal(result.receipt.authoritative, false);
      assert.match(
        result.receipt.authorityLimitations.join(),
        /changed|unavailable/u,
      );
    }));
}

test("a required command with excessive output cannot Pass or hang verification", async () =>
  withProject(async (root) => {
    await configure(root, {
      requiredCommands: mutator(
        "setInterval(()=>process.stdout.write('x'.repeat(65536)),1)",
      ),
    });
    const result = await execute("verify", root);
    assert.equal(result.receipt.verdict, "ToolFailure");
    assert.equal(result.receipt.requiredCommands[0].status, "Unavailable");
  }));

test("an entirely excluded Markdown scope cannot Pass", async () =>
  withProject(async (root) => {
    await configure(root, { excludedGlobs: ["docs/**"], requiredCommands: [] });
    const result = await execute("verify", root);
    assert.equal(result.receipt.scope.scannedPaths.length, 0);
    assert.equal(result.receipt.verdict, "Inconclusive");
  }));

test("artifact directory symlink is rejected without changing the target", async () =>
  withProject(async (root) => {
    const destination = resolve(root, "untouched");
    await mkdir(destination);
    await writeFile(resolve(destination, "receipt.json"), "sentinel");
    await symlink(destination, resolve(root, ".ste-assay"));
    const result = await execute("verify", root);
    await assert.rejects(writeArtifacts(root, result), /directory/u);
    assert.equal(
      await readFile(resolve(destination, "receipt.json"), "utf8"),
      "sentinel",
    );
  }));

for (const kind of ["symlink", "hardlink"] as const) {
  test(`artifact ${kind} is rejected and CLI cannot report Pass`, async () =>
    withProject(async (root) => {
      const original = await readFile(resolve(root, "docs/guide.md"), "utf8");
      await mkdir(resolve(root, ".ste-assay"));
      const input = resolve(root, "docs/guide.md"),
        output = resolve(root, ".ste-assay/report.sarif");
      if (kind === "symlink") await symlink(input, output);
      else await link(input, output);
      const cli = spawnSync(
        process.execPath,
        [resolve("dist/src/cli.js"), "verify", root],
        { encoding: "utf8" },
      );
      assert.equal(cli.status, 2);
      assert.match(cli.stdout, /ToolFailure authoritative=false/u);
      assert.equal(await readFile(input, "utf8"), original);
    }));
}

test("output/configuration overlap is rejected before writing either artifact", async () =>
  withProject(async (root) => {
    await mkdir(resolve(root, ".ste-assay"));
    const glossary = await readFile(resolve(root, "glossary.json"), "utf8");
    await writeFile(resolve(root, ".ste-assay/receipt.json"), glossary);
    await configure(root, { glossaryPath: ".ste-assay/receipt.json" });
    const result = await execute("verify", root);
    assert.equal(result.receipt.verdict, "Pass");
    await assert.rejects(writeArtifacts(root, result), /overlaps/u);
    assert.equal(
      await readFile(resolve(root, ".ste-assay/receipt.json"), "utf8"),
      glossary,
    );
  }));

test("unchanged inputs retain a repeatable Pass and safe artifacts", async () =>
  withProject(async (root) => {
    const one = await execute("verify", root);
    assert.equal(one.receipt.verdict, "Pass");
    await writeArtifacts(root, one);
    const two = await execute("verify", root);
    assert.equal(two.receipt.verdict, "Pass");
    assert.equal(
      two.receipt.source.contentDigest,
      one.receipt.source.contentDigest,
    );
    await writeArtifacts(root, two);
  }));

test("an unwritable SARIF destination cannot leave a new authoritative receipt", async () =>
  withProject(async (root) => {
    const { chmod } = await import("node:fs/promises");
    await mkdir(resolve(root, ".ste-assay"));
    const sarif = resolve(root, ".ste-assay/report.sarif");
    await writeFile(sarif, "prior-sarif");
    await chmod(sarif, 0o444);
    try {
      const result = await execute("verify", root);
      assert.equal(result.receipt.verdict, "Pass");
      await assert.rejects(writeArtifacts(root, result));
      await assert.rejects(readFile(resolve(root, ".ste-assay/receipt.json")));
      assert.equal(await readFile(sarif, "utf8"), "prior-sarif");
    } finally {
      await chmod(sarif, 0o644);
    }
  }));

test("a missing target never overwrites parent evidence", async () =>
  withProject(async (root) => {
    await mkdir(resolve(root, ".ste-assay"));
    const artifact = resolve(root, ".ste-assay/receipt.json");
    await writeFile(artifact, "preserved-parent-receipt");
    const cli = spawnSync(
      process.execPath,
      [resolve("dist/src/cli.js"), "verify", resolve(root, "does-not-exist")],
      { encoding: "utf8" },
    );
    assert.equal(cli.status, 2);
    assert.match(cli.stdout, /ToolFailure authoritative=false/u);
    assert.equal(await readFile(artifact, "utf8"), "preserved-parent-receipt");
  }));

for (const input of [
  "docs/guide.md",
  ".steassay.json",
  "glossary.json",
  "vocabulary.json",
]) {
  test(`malformed UTF-8 in ${input} cannot produce authoritative Pass`, async () =>
    withProject(async (root) => {
      const path = resolve(root, input);
      const before = await readFile(path);
      // Put an invalid byte inside a JSON string, so replacement decoding would
      // silently turn it into valid JSON rather than exposing a parse error.
      const bytes = input.endsWith(".md")
        ? Buffer.concat([before, Buffer.from([0xff])])
        : Buffer.concat([
            Buffer.from(
              before.toString("utf8").trimEnd().slice(0, -1) +
                ',"encodingNote":"',
            ),
            Buffer.from([0xff]),
            Buffer.from('"}\n'),
          ]);
      await writeFile(path, bytes.toString("utf8"));
      assert.equal((await execute("verify", root)).receipt.verdict, "Pass");
      await writeFile(path, bytes);
      const result = await execute("verify", root);
      assert.equal(result.receipt.verdict, "Inconclusive");
      assert.equal(result.receipt.authoritative, false);
    }));
}

for (const replacement of ["file", "directory"] as const) {
  test(`a command replacing the target with another ${replacement} cannot redirect artifact publication`, async () =>
    withProject(async (parent) => {
      const subject = resolve(parent, "subject");
      await cp(resolve("tests/fixtures/good"), subject, { recursive: true });
      await mkdir(resolve(parent, ".ste-assay"));
      const parentReceipt = resolve(parent, ".ste-assay/receipt.json");
      await writeFile(parentReceipt, "preserved-parent");
      const replace =
        replacement === "file"
          ? "f.writeFileSync(root,'replacement')"
          : "f.mkdirSync(root);f.mkdirSync(root+'/.ste-assay');f.writeFileSync(root+'/.ste-assay/receipt.json','preserved-new-root')";
      await configure(subject, {
        requiredCommands: mutator(
          "const f=require('node:fs'),root=process.cwd();f.renameSync(root,root+'.moved');" +
            replace,
        ),
      });
      const result = await execute("verify", subject);
      assert.equal(result.receipt.verdict, "Inconclusive");
      await assert.rejects(
        writeArtifacts(subject, result),
        /root or kind changed/u,
      );
      assert.equal(await readFile(parentReceipt, "utf8"), "preserved-parent");
      if (replacement === "directory")
        assert.equal(
          await readFile(resolve(subject, ".ste-assay/receipt.json"), "utf8"),
          "preserved-new-root",
        );
    }));
}

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, writeFile, mkdir, rm } from "node:fs/promises";
import os from "node:os";
import { join, resolve } from "node:path";
import { execute } from "../dist/src/evidence.js";

const binary = resolve(
  "native",
  "target",
  "debug",
  process.platform === "win32" ? "ste-assay.exe" : "ste-assay",
);
const policy = JSON.parse(
  await readFile("tests/fixtures/good/.steassay.json", "utf8"),
);
const glossary = await readFile("tests/fixtures/good/glossary.json", "utf8");
const vocabulary = await readFile(
  "tests/fixtures/good/vocabulary.json",
  "utf8",
);
const ruleIds = ["01", "02", "03", "04", "05", "06", "08", "09", "10"];
const samples = await Promise.all(
  ruleIds.flatMap((rule) =>
    ["good", "bad"].map(async (kind) => {
      const label = "STE-S" + rule + "/" + kind;
      return [
        label,
        await readFile("tests/fixtures/rules/" + label + ".md", "utf8"),
      ];
    }),
  ),
);
samples.push(
  ["Unicode boundary", "# Guide\n\n🙂 Open a whitelist. Open whitelisté.\n"],
  [
    "CRLF and inline text",
    "# Guide\r\n\r\n> Open the daemon.\r\n\r\n\u0060UPS\u0060 and API.\r\n",
  ],
);
for (const [label, markdown] of samples) {
  const root = await mkdtemp(join(os.tmpdir(), "ste-native-parity-"));
  try {
    await mkdir(join(root, "docs"));
    await writeFile(join(root, "docs", "guide.md"), markdown);
    await writeFile(
      join(root, ".steassay.json"),
      JSON.stringify({
        ...policy,
        requiredCommands: [],
        includeGlobs: ["docs/**/*.md"],
      }),
    );
    await writeFile(join(root, "glossary.json"), glossary);
    await writeFile(join(root, "vocabulary.json"), vocabulary);
    const expected = (await execute("scan", root)).receipt;
    const output = spawnSync(binary, ["scan", root, "--json"], {
      encoding: "utf8",
    });
    assert.ok(output.stdout, output.error?.message ?? output.stderr);
    const native = JSON.parse(output.stdout);
    for (const key of [
      "findings",
      "findingsDigest",
      "scope",
      "source",
      "configuration",
      "verdict",
      "authoritative",
    ]) {
      assert.deepEqual(native[key], expected[key], label + " " + key);
    }
    process.stdout.write(
      [label, native.verdict, native.findings.length + " findings"].join(
        " · ",
      ) + "\n",
    );
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}
process.stdout.write(
  "Parity verified for " + samples.length + " Markdown specimens.\n",
);

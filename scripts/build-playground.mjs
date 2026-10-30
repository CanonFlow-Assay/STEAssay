import { createHash } from "node:crypto";
import { cp, mkdir, readFile, writeFile } from "node:fs/promises";
import { resolve } from "node:path";

const root = process.cwd();
const source = resolve(root, "playground");
const output = resolve(root, "dist", "playground");

await mkdir(output, { recursive: true });
await Promise.all(
  ["index.html", "styles.css"].map((file) =>
    cp(resolve(source, file), resolve(output, file)),
  ),
);
await mkdir(resolve(output, "core"), { recursive: true });
await Promise.all([
  cp(
    resolve(root, "dist", "src", "core", "analyzer.js"),
    resolve(output, "core", "analyzer.js"),
  ),
  cp(resolve(root, "dist", "src", "rules.js"), resolve(output, "rules.js")),
]);
const previewPath = resolve(output, "preview.js");
const preview = await readFile(previewPath, "utf8");
await writeFile(
  previewPath,
  preview.replace("../src/core/analyzer.js", "./core/analyzer.js"),
  "utf8",
);

const digest = (data) => createHash("sha256").update(data).digest("hex");
const sourceFiles = [
  "playground/app.ts",
  "playground/preview.ts",
  "playground/investigation.ts",
  "playground/samples.ts",
  "playground/index.html",
  "playground/styles.css",
  "src/core/analyzer.ts",
  "src/rules.ts",
  "scripts/build-playground.mjs",
  "scripts/try-investigations.mjs",
];
const compiledFiles = [
  "app.js",
  "preview.js",
  "investigation.js",
  "samples.js",
  "core/analyzer.js",
  "rules.js",
  "index.html",
  "styles.css",
];
const sourcePins = Object.fromEntries(
  await Promise.all(
    sourceFiles.map(async (file) => [
      file,
      digest(await readFile(resolve(root, file))),
    ]),
  ),
);
const compiledPins = Object.fromEntries(
  await Promise.all(
    compiledFiles.map(async (file) => [
      file,
      digest(await readFile(resolve(output, file))),
    ]),
  ),
);
await writeFile(
  resolve(output, "build-manifest.json"),
  JSON.stringify(
    {
      schema: "ste-playground-build/0.1",
      source: sourcePins,
      compiled: compiledPins,
    },
    null,
    2,
  ) + "\n",
);

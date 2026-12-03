import { execFileSync } from "node:child_process";
import { cp, copyFile, mkdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const inside = (path) => fileURLToPath(new URL(path, import.meta.url));
const output = inside("../dist/native-playground");
const run = (program, args) =>
  execFileSync(program, args, { cwd: root, stdio: "inherit" });

await mkdir(output, { recursive: true });
run(process.execPath, [
  "node_modules/typescript/bin/tsc",
  "--project",
  "native/playground/tsconfig.json",
  "--outDir",
  output,
]);
run("cargo", [
  "+1.98.1",
  "build",
  "--manifest-path",
  "native/Cargo.toml",
  "--locked",
  "--release",
  "--package",
  "steassay-web",
  "--target",
  "wasm32-unknown-unknown",
]);
run("wasm-bindgen", [
  "--target",
  "web",
  "--no-typescript",
  "--out-dir",
  inside("../dist/native-playground/pkg/"),
  "native/target/wasm32-unknown-unknown/release/steassay_web.wasm",
]);
await copyFile(
  inside("../native/playground/index.html"),
  inside("../dist/native-playground/index.html"),
);
await copyFile(
  inside("../native/playground/styles.css"),
  inside("../dist/native-playground/styles.css"),
);
await cp(
  inside("../dist/playground/"),
  inside("../dist/native-playground/classic/"),
  { recursive: true },
);

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const nodeDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = path.resolve(nodeDir, "..");

const copies = [
  ["spec", "spec"],
  ["LICENSE", "LICENSE"],
  ["README.md", "README.md"],
  ["CHANGELOG.md", "CHANGELOG.md"],
];

for (const [srcRel, dstRel] of copies) {
  const src = path.join(repoRoot, srcRel);
  const dst = path.join(nodeDir, dstRel);
  if (fs.existsSync(src)) {
    fs.cpSync(src, dst, { recursive: true, force: true });
  }
}

const cliEntry = path.join(nodeDir, "dist", "cli", "index.js");
if (fs.existsSync(cliEntry) && process.platform !== "win32") {
  fs.chmodSync(cliEntry, 0o755);
}

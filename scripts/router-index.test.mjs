import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { discoverSkills, renderRouterMd, validateRouterIndex } from "./router-index.mjs";

function makeTempRepo() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "router-idx-"));
  const writeSkill = (cat, name, desc) => {
    const p = path.join(dir, "skills", cat, name);
    fs.mkdirSync(p, { recursive: true });
    fs.writeFileSync(
      path.join(p, "SKILL.md"),
      `---\nname: ${name}\ndescription: ${desc}\n---\n# ${name}\n`,
      "utf8"
    );
  };
  writeSkill("core", "sort-the-issue", "Triage complex tasks.");
  writeSkill("community", "alpha-tool", "Alpha helper skill.");
  writeSkill("community", "beta-tool", "Beta helper skill.");
  fs.mkdirSync(path.join(dir, "catalog"), { recursive: true });
  fs.writeFileSync(
    path.join(dir, "catalog", "manifest.json"),
    JSON.stringify({ schema_version: "1", skills: [{ name: "sort-the-issue", path: "skills/core/sort-the-issue/SKILL.md" }] }),
    "utf8"
  );
  const skills = discoverSkills(dir);
  fs.writeFileSync(path.join(dir, "router.md"), renderRouterMd(skills), "utf8");
  return dir;
}

test("valid generated router.md passes validation", () => {
  const dir = makeTempRepo();
  const res = validateRouterIndex(dir);
  assert.equal(res.total, 3);
  assert.deepEqual(res.categories, { community: 2, core: 1 });
  fs.rmSync(dir, { recursive: true, force: true });
});

test("detects skill missing from router.md", () => {
  const dir = makeTempRepo();
  const p = path.join(dir, "skills", "community", "gamma-tool");
  fs.mkdirSync(p, { recursive: true });
  fs.writeFileSync(path.join(p, "SKILL.md"), "---\nname: gamma-tool\ndescription: Gamma.\n---\n", "utf8");
  assert.throws(() => validateRouterIndex(dir), /Total skill count mismatch|missing from router\.md/);
  fs.rmSync(dir, { recursive: true, force: true });
});

test("detects stale entry pointing to nonexistent path", () => {
  const dir = makeTempRepo();
  fs.rmSync(path.join(dir, "skills", "community", "beta-tool"), { recursive: true, force: true });
  const md = fs.readFileSync(path.join(dir, "router.md"), "utf8").replace("**Total skills:** `3`", "**Total skills:** `2`").replace("**community:** `2`", "**community:** `1`");
  fs.writeFileSync(path.join(dir, "router.md"), md, "utf8");
  assert.throws(() => validateRouterIndex(dir), /Stale or nonexistent path/);
  fs.rmSync(dir, { recursive: true, force: true });
});

test("detects duplicate skill entries", () => {
  const dir = makeTempRepo();
  const md = fs.readFileSync(path.join(dir, "router.md"), "utf8");
  const dupLine = md.split(/\r?\n/).find((l) => l.includes("skills/community/alpha-tool/SKILL.md"));
  fs.writeFileSync(path.join(dir, "router.md"), md + "\n" + dupLine + "\n", "utf8");
  assert.throws(() => validateRouterIndex(dir), /Duplicate skill entry/);
  fs.rmSync(dir, { recursive: true, force: true });
});

test("detects incorrect category assignment", () => {
  const dir = makeTempRepo();
  const md = fs.readFileSync(path.join(dir, "router.md"), "utf8").replace(
    "| `alpha-tool` | `community` |",
    "| `alpha-tool` | `core` |"
  );
  fs.writeFileSync(path.join(dir, "router.md"), md, "utf8");
  assert.throws(() => validateRouterIndex(dir), /Incorrect category/);
  fs.rmSync(dir, { recursive: true, force: true });
});

test("detects missing mandatory metadata in SKILL.md", () => {
  const dir = makeTempRepo();
  fs.writeFileSync(path.join(dir, "skills", "community", "alpha-tool", "SKILL.md"), "---\nname: alpha-tool\n---\n", "utf8");
  assert.throws(() => validateRouterIndex(dir), /missing mandatory frontmatter description/);
  fs.rmSync(dir, { recursive: true, force: true });
});

test("detects incorrect total skill count", () => {
  const dir = makeTempRepo();
  const md = fs.readFileSync(path.join(dir, "router.md"), "utf8").replace("**Total skills:** `3`", "**Total skills:** `99`");
  fs.writeFileSync(path.join(dir, "router.md"), md, "utf8");
  assert.throws(() => validateRouterIndex(dir), /Total skill count mismatch/);
  fs.rmSync(dir, { recursive: true, force: true });
});

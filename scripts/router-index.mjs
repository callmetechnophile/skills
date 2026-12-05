#!/usr/bin/env node
/**
 * Authoritative Skill Discovery Index Generator & Validator for `router.md`.
 *
 * Usage:
 *   node scripts/router-index.mjs --generate   # (Re)generate router.md from disk SKILL.md files
 *   node scripts/router-index.mjs --check      # Validate router.md against disk + catalog/manifest.json
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const DEFAULT_ROOT = path.resolve(__dirname, "..");

const EXCLUDED_DIRS = new Set([
  ".git",
  "target",
  "node_modules",
  "tests",
  ".venv",
  ".ort-venv",
  "benchmarks",
  "docs",
  "crates",
  "scripts",
  ".github",
]);

/** Clean text for single-line Markdown table cells. */
function cleanCell(val, fallback = "Not specified") {
  if (val === undefined || val === null) return fallback;
  const s = String(val).replace(/\r?\n+/g, " ").replace(/\s+/g, " ").trim();
  if (!s) return fallback;
  return s.replace(/\|/g, "\\|");
}

/** Parse simple YAML frontmatter from a SKILL.md file without external dependencies. */
export function parseFrontmatter(content) {
  const m = content.match(/^---\r?\n([\s\S]*?)\r?\n---/);
  const meta = {};
  if (!m) return meta;
  const lines = m[1].split(/\r?\n/);
  let currentKey = null;
  let blockMode = null;
  let blockLines = [];

  const flushBlock = () => {
    if (currentKey && blockLines.length > 0) {
      meta[currentKey] = blockLines.join(" ").trim();
    }
    currentKey = null;
    blockMode = null;
    blockLines = [];
  };

  for (const line of lines) {
    if (blockMode) {
      if (/^\s+/.test(line) || line.trim() === "") {
        blockLines.push(line.trim());
        continue;
      }
      flushBlock();
    }
    const kv = line.match(/^([A-Za-z0-9_-]+):\s*(.*)$/);
    if (!kv) {
      if (currentKey && /^\s+-\s+(.+)$/.test(line)) {
        const item = line.replace(/^\s+-\s+/, "").trim().replace(/^["']|["']$/g, "");
        if (!Array.isArray(meta[currentKey])) meta[currentKey] = [];
        meta[currentKey].push(item);
      }
      continue;
    }
    const key = kv[1];
    let rawVal = kv[2].trim();
    if (rawVal === "|" || rawVal === ">" || rawVal === "|-" || rawVal === ">-") {
      currentKey = key;
      blockMode = rawVal;
      blockLines = [];
      continue;
    }
    currentKey = key;
    if (rawVal.startsWith("[") && rawVal.endsWith("]")) {
      const inner = rawVal.slice(1, -1).trim();
      meta[key] = inner
        ? inner.split(",").map((x) => x.trim().replace(/^["']|["']$/g, "")).filter(Boolean)
        : [];
    } else if (rawVal) {
      meta[key] = rawVal.replace(/^["']|["']$/g, "");
    } else {
      meta[key] = "";
    }
  }
  flushBlock();
  return meta;
}

/** Recursively discover all real SKILL.md files in the repository. */
export function discoverSkills(rootDir = DEFAULT_ROOT) {
  const found = [];

  function walk(dir) {
    const entries = fs.readdirSync(dir, { withFileTypes: true });
    const skillMd = entries.find((e) => e.isFile() && e.name === "SKILL.md");
    if (skillMd) {
      const full = path.join(dir, skillMd.name);
      const relPath = path.relative(rootDir, full).replace(/\\/g, "/");
      // Determine category from top-level directory under skills/ (core, community, etc.)
      const parts = relPath.split("/");
      const category = parts[0] === "skills" && parts.length >= 3 ? parts[1] : parts[0];
      const dirId = parts.length >= 2 ? parts[parts.length - 2] : path.basename(dir);
      const content = fs.readFileSync(full, "utf8");
      const fm = parseFrontmatter(content);
      const skillName = dirId;
      const description = cleanCell(fm.description, "See SKILL.md for instructions.");
      const activation = fm.when_to_use
        ? cleanCell(fm.when_to_use)
        : description !== "See SKILL.md for instructions."
          ? description
          : "Match task against SKILL.md instructions.";
      const inputs = cleanCell(fm.inputs, "Task prompt / context (see SKILL.md)");
      const outputs = cleanCell(fm.outputs, "Skill-specific guidance or artifacts (see SKILL.md)");
      const depsList = [];
      if (fm.tools) depsList.push(Array.isArray(fm.tools) ? fm.tools.join(", ") : String(fm.tools));
      if (fm.dependencies) {
        depsList.push(Array.isArray(fm.dependencies) ? fm.dependencies.join(", ") : String(fm.dependencies));
      }
      const dependencies = cleanCell(depsList.join("; "), "None documented");
      const constraintParts = [];
      if (fm.risk) constraintParts.push(`risk=${fm.risk}`);
      if (fm.license) constraintParts.push(`license=${fm.license}`);
      if (fm.constraints) constraintParts.push(String(fm.constraints));
      const constraints = cleanCell(constraintParts.join("; "), "Follow SKILL.md & TrustScanner policy");
      const related = fm.related
        ? cleanCell(Array.isArray(fm.related) ? fm.related.join(", ") : String(fm.related))
        : fm.tags
          ? cleanCell(`tags: ${Array.isArray(fm.tags) ? fm.tags.join(", ") : String(fm.tags)}`)
          : "None documented";

      found.push({
        id: dirId,
        name: cleanCell(skillName, dirId),
        category,
        subCategory: fm.category ? cleanCell(fm.category) : null,
        relPath,
        description,
        activation,
        inputs,
        outputs,
        dependencies,
        constraints,
        related,
      });
      return; // Prune recursion once SKILL.md is found (matches LocalRegistry::scan_dir)
    }

    for (const ent of entries) {
      if (ent.isDirectory() && !EXCLUDED_DIRS.has(ent.name)) {
        walk(path.join(dir, ent.name));
      }
    }
  }

  walk(rootDir);

  let filtered = found;
  if (found.length > 0 && fs.existsSync(path.join(rootDir, ".git"))) {
    try {
      const ignoredRaw = execFileSync("git", ["check-ignore", "--stdin"], {
        cwd: rootDir,
        input: found.map((s) => s.relPath).join("\n"),
        encoding: "utf8",
      });
      const ignored = new Set(ignoredRaw.split(/\r?\n/).map((l) => l.trim()).filter(Boolean));
      if (ignored.size > 0) {
        filtered = found.filter((s) => !ignored.has(s.relPath));
      }
    } catch (err) {
      // git check-ignore exits with status 1 when no paths are ignored.
      if (err.status !== 1) throw err;
    }
  }

  filtered.sort((a, b) => a.category.localeCompare(b.category) || a.id.localeCompare(b.id) || a.relPath.localeCompare(b.relPath));
  return filtered;
}

/** Render the full router.md document. */
export function renderRouterMd(skills) {
  const countsByCategory = new Map();
  for (const s of skills) {
    countsByCategory.set(s.category, (countsByCategory.get(s.category) ?? 0) + 1);
  }
  const categories = [...countsByCategory.keys()].sort();
  const communitySkills = skills.filter((s) => s.category === "community");
  const letters = [...new Set(communitySkills.map((s) => {
    const ch = s.id[0]?.toUpperCase() ?? "#";
    return /[A-Z]/.test(ch) ? ch : "#";
  }))].sort();

  const lines = [
    "# Skill Router — Authoritative Skill Discovery Index",
    "",
    "This file is the authoritative navigation index for every skill in `callmetechnophile/skills`.",
    "",
    "---",
    "",
    "## Agent Routing Instructions",
    "",
    "1. Read `router.md` before selecting a skill.",
    "2. Match the task's intent and required output against skill descriptions and activation conditions.",
    "3. Open the selected skill's actual instruction file (`SKILL.md`) before executing it.",
    "4. Check prerequisites, dependencies, and constraints.",
    "5. Prefer the narrowest skill that fully addresses the task.",
    "6. Combine skills only when the task genuinely requires multiple capabilities.",
    "7. If no skill matches, state that no matching skill exists. Do not fabricate a skill.",
    "8. If a skill is missing, incomplete, or has invalid metadata, report the issue instead of silently assuming its behavior.",
    "",
    "---",
    "",
    "## Repository Skill Inventory",
    "",
    `- **Total skills:** \`${skills.length}\``,
    ...categories.map((cat) => `- **${cat}:** \`${countsByCategory.get(cat)}\``),
    "",
    "---",
    "",
    "## Table of Contents",
    "",
    "- [Agent Routing Instructions](#agent-routing-instructions)",
    "- [Repository Skill Inventory](#repository-skill-inventory)",
    ...categories.map((cat) => `- [Category: \`${cat}\` (${countsByCategory.get(cat)})](#category-${cat})`),
    "- [Cross-Skill Relationships](#cross-skill-relationships)",
    "- [Adding a New Skill & Updating the Index](#adding-a-new-skill--updating-the-index)",
    "- [Maintenance Policy](#maintenance-policy)",
    "",
  ];

  const renderTableHeader = () => [
    "| Skill name | Category | Relative path | Description | Activation conditions | Inputs | Outputs | Dependencies | Constraints | Related skills |",
    "|---|---|---|---|---|---|---|---|---|---|",
  ];

  const renderRow = (s) => {
    const catLabel = s.subCategory ? `${s.category} (${s.subCategory})` : s.category;
    return `| \`${s.name}\` | \`${catLabel}\` | [${s.relPath}](${s.relPath}) | ${s.description} | ${s.activation} | ${s.inputs} | ${s.outputs} | ${s.dependencies} | ${s.constraints} | ${s.related} |`;
  };

  for (const cat of categories) {
    const catSkills = skills.filter((s) => s.category === cat);
    lines.push(`---`, "", `## Category: \`${cat}\` (${catSkills.length})`, "");
    if (cat === "community" && letters.length > 0) {
      lines.push(
        "**Jump by initial:** " +
          letters.map((l) => `[${l}](#community-${l === "#" ? "num" : l.toLowerCase()})`).join(" · "),
        ""
      );
      for (const l of letters) {
        const bucket = catSkills.filter((s) => {
          const ch = s.id[0]?.toUpperCase() ?? "#";
          return (/[A-Z]/.test(ch) ? ch : "#") === l;
        });
        const anchor = l === "#" ? "num" : l.toLowerCase();
        lines.push(`### Community ${l} (${bucket.length})`, `<a id="community-${anchor}"></a>`, "");
        lines.push(...renderTableHeader());
        for (const s of bucket) lines.push(renderRow(s));
        lines.push("");
      }
    } else {
      lines.push(...renderTableHeader());
      for (const s of catSkills) lines.push(renderRow(s));
      lines.push("");
    }
  }

  lines.push(
    "---",
    "",
    "## Cross-Skill Relationships",
    "",
    "- **Core Triage -> Routing Pipeline:** [`sort-the-issue`](skills/core/sort-the-issue/SKILL.md) decomposes ambiguous or multi-component engineering requests into structured work packages before [`automatic-skill-router`](skills/core/automatic-skill-router/SKILL.md) discovers, ranks, trust-scans, and schedules specialist community skills.",
    "- **Canonical Manifest Alignment:** `catalog/manifest.json` lists locally authored core skills (`sort-the-issue`, `automatic-skill-router`), while `skills/community/` stores imported community skills indexed in `catalog/skills.db`.",
    "",
    "---",
    "",
    "## Adding a New Skill & Updating the Index",
    "",
    "1. Create `skills/<category>/<skill-id>/SKILL.md` with valid YAML frontmatter (`name` and `description` required).",
    "2. Regenerate `router.md`:",
    "   ```bash",
    "   node scripts/router-index.mjs --generate",
    "   ```",
    "3. Validate the index and tests:",
    "   ```bash",
    "   node scripts/router-index.mjs --check",
    "   node --test scripts/router-index.test.mjs",
    "   ```",
    "",
    "---",
    "",
    "## Maintenance Policy",
    "",
    "> Every skill addition, removal, rename, or metadata change must update `router.md` in the same pull request.",
    ""
  );

  return lines.join("\n");
}

/** Parse and validate router.md against disk skills and catalog/manifest.json. */
export function validateRouterIndex(rootDir = DEFAULT_ROOT) {
  const routerPath = path.join(rootDir, "router.md");
  if (!fs.existsSync(routerPath)) {
    throw new Error("Missing router.md at repository root");
  }
  const md = fs.readFileSync(routerPath, "utf8");
  const diskSkills = discoverSkills(rootDir);
  const diskByPath = new Map(diskSkills.map((s) => [s.relPath, s]));

  // Check total and category counts declared in router.md
  const totalMatch = md.match(/-\s+\*\*Total skills:\*\*\s+`(\d+)`/);
  if (!totalMatch) {
    throw new Error("router.md is missing '**Total skills:** `N`'");
  }
  const declaredTotal = Number(totalMatch[1]);
  if (declaredTotal !== diskSkills.length) {
    throw new Error(`Total skill count mismatch: router.md declares ${declaredTotal}, disk has ${diskSkills.length}`);
  }

  const countsByCat = new Map();
  for (const s of diskSkills) countsByCat.set(s.category, (countsByCat.get(s.category) ?? 0) + 1);
  for (const [cat, count] of countsByCat.entries()) {
    const catRe = new RegExp(`-\\s+\\*\\*${cat}:\\*\\*\\s+\`(\\d+)\``);
    const cm = md.match(catRe);
    if (!cm || Number(cm[1]) !== count) {
      throw new Error(`Category count mismatch for '${cat}': router.md=${cm?.[1] ?? "missing"}, disk=${count}`);
    }
  }

  // Parse all skill table rows in router.md
  const seenPaths = new Set();
  const seenNames = new Set();
  const rowRe = /^\|\s*`([^`]+)`\s*\|\s*`([^`]+)`\s*\|\s*\[([^\]]+)\]\(([^)]+)\)\s*\|\s*([^|]*)\|/;
  for (const line of md.split(/\r?\n/)) {
    const m = line.match(rowRe);
    if (!m) continue;
    const [, skillName, catField, linkText, relPath, desc] = m;
    if (!skillName.trim() || !desc.trim()) {
      throw new Error(`Missing mandatory metadata in router.md row for '${relPath}'`);
    }
    if (linkText !== relPath) {
      throw new Error(`Mismatched link text and target in router.md: '${linkText}' != '${relPath}'`);
    }
    if (seenPaths.has(relPath)) {
      throw new Error(`Duplicate skill entry in router.md for path '${relPath}'`);
    }
    if (seenNames.has(skillName)) {
      throw new Error(`Duplicate skill name in router.md: '${skillName}'`);
    }
    seenPaths.add(relPath);
    seenNames.add(skillName);

    const disk = diskByPath.get(relPath);
    if (!disk) {
      throw new Error(`Stale or nonexistent path in router.md: '${relPath}'`);
    }
    const baseCat = catField.split(" ")[0];
    if (baseCat !== disk.category) {
      throw new Error(`Incorrect category for '${relPath}': router.md='${baseCat}', disk='${disk.category}'`);
    }
  }

  for (const s of diskSkills) {
    if (!seenPaths.has(s.relPath)) {
      throw new Error(`Skill on disk is missing from router.md: '${s.relPath}'`);
    }
    if (!s.description || s.description === "See SKILL.md for instructions.") {
      throw new Error(`Skill on disk is missing mandatory frontmatter description: '${s.relPath}'`);
    }
  }

  // Cross-check against canonical catalog/manifest.json if present
  const manifestPath = path.join(rootDir, "catalog", "manifest.json");
  if (fs.existsSync(manifestPath)) {
    const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
    for (const entry of manifest.skills ?? []) {
      if (!seenPaths.has(entry.path)) {
        throw new Error(`catalog/manifest.json skill '${entry.path}' is missing from router.md`);
      }
    }
  }

  return { total: diskSkills.length, categories: Object.fromEntries(countsByCat) };
}

if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url))) {
  const mode = process.argv[2];
  if (mode === "--generate") {
    const skills = discoverSkills(DEFAULT_ROOT);
    const out = renderRouterMd(skills);
    fs.writeFileSync(path.join(DEFAULT_ROOT, "router.md"), out, "utf8");
    console.log(`Generated router.md (${skills.length} skills indexed).`);
  } else if (mode === "--check") {
    const res = validateRouterIndex(DEFAULT_ROOT);
    console.log(`VALIDATION PASS: router.md matches disk (${res.total} skills: ${JSON.stringify(res.categories)}).`);
  } else {
    console.error("Usage: node scripts/router-index.mjs [--generate | --check]");
    process.exit(2);
  }
}

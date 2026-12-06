import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

export interface SkillMetadata {
  id: string;
  name: string;
  slug: string;
  description: string;
  tags: string[];
  path: string | null;
  repository: string | null;
  skill_directory: string | null;
  license: string | null;
  verified: boolean;
  supported_agents: string[] | null;
  stars: number;
  security_status: string;
  registry: string;
  source: string;
}

export function computeSha256(content: string | Buffer): string {
  return crypto.createHash("sha256").update(content).digest("hex");
}

export function computeDirectorySha256(dirPath: string): string {
  const files: string[] = [];
  function walk(cur: string, relBase: string): void {
    const entries = fs.readdirSync(cur, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name));
    for (const ent of entries) {
      if (ent.name.startsWith(".skill-router") || ent.name.startsWith(".staging.") || ent.name.startsWith(".backup.")) {
        continue;
      }
      const full = path.join(cur, ent.name);
      const rel = relBase ? `${relBase}/${ent.name}` : ent.name;
      if (ent.isDirectory()) walk(full, rel);
      else if (ent.isFile()) files.push(rel);
    }
  }
  walk(dirPath, "");
  files.sort();
  const hash = crypto.createHash("sha256");
  for (const rel of files) {
    hash.update(rel);
    hash.update("\0");
    hash.update(fs.readFileSync(path.join(dirPath, rel)));
    hash.update("\0");
  }
  return hash.digest("hex");
}

export function parseFrontmatter(raw: string): Record<string, string> {
  const match = raw.match(/^---\r?\n([\s\S]*?)\r?\n---/);
  if (!match) return {};
  const out: Record<string, string> = {};
  for (const line of match[1].split(/\r?\n/)) {
    const idx = line.indexOf(":");
    if (idx > 0) {
      const k = line.slice(0, idx).trim();
      const v = line.slice(idx + 1).trim().replace(/^["']|["']$/g, "");
      if (k) out[k] = v;
    }
  }
  return out;
}

export class LocalRegistry {
  constructor(private readonly rootDir: string) {}

  getAllSkills(): SkillMetadata[] {
    const results: SkillMetadata[] = [];
    for (const scope of ["core", "community"]) {
      const base = path.join(this.rootDir, "skills", scope);
      if (!fs.existsSync(base)) continue;
      for (const ent of fs.readdirSync(base, { withFileTypes: true })) {
        if (!ent.isDirectory()) continue;
        const skillMd = path.join(base, ent.name, "SKILL.md");
        if (!fs.existsSync(skillMd)) continue;
        const raw = fs.readFileSync(skillMd, "utf8");
        const fm = parseFrontmatter(raw);
        const name = fm.name || ent.name;
        results.push({
          id: `${scope}/${ent.name}`,
          name,
          slug: ent.name,
          description: fm.description || "",
          tags: fm.tags ? fm.tags.split(",").map((t) => t.trim()).filter(Boolean) : [scope],
          path: `skills/${scope}/${ent.name}/SKILL.md`,
          repository: null,
          skill_directory: null,
          license: fm.license || null,
          verified: scope === "core",
          supported_agents: null,
          stars: 0,
          security_status: "approved",
          registry: `local-${scope}`,
          source: `skills/${scope}/${ent.name}`,
        });
      }
    }
    return results.sort((a, b) => a.id.localeCompare(b.id));
  }
}

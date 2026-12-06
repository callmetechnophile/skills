import fs from 'node:fs';
import path from 'node:path';
import { LocalRegistry, SkillMetadata, computeSha256 } from '../skill-registry/index.js';

export interface CatalogIndexEntry {
  id: string;
  name: string;
  description: string;
  category: string;
  tags: string[];
  triggers: string[];
  path: string;
  sha256: string;
  indexed_at: string;
}

export interface CatalogIndex {
  schema_version: string;
  generated_at: string;
  total_skills: number;
  entries: CatalogIndexEntry[];
}

export interface CatalogStats {
  total_skills: number;
  categories: Record<string, number>;
  index_path: string;
  exists: boolean;
}

export class DirectoryResolver {
  public resolveSkillsDir(rootDir: string, configuredDir?: string): string {
    if (configuredDir) {
      return path.isAbsolute(configuredDir) ? configuredDir : path.resolve(rootDir, configuredDir);
    }
    const candidates = [
      path.join(rootDir, 'skills'),
      path.join(rootDir, '.agents', 'skills'),
    ];
    for (const c of candidates) {
      if (fs.existsSync(c)) return c;
    }
    return candidates[0];
  }

  public resolveCatalogueIndexPath(rootDir: string, configuredPath?: string): string {
    const base = configuredPath
      ? (path.isAbsolute(configuredPath) ? configuredPath : path.resolve(rootDir, configuredPath))
      : path.join(rootDir, 'catalog');
    return base.endsWith('.json') ? base : path.join(base, 'catalogue-index.json');
  }
}

export class CatalogueStore {
  private readonly indexPath: string;

  constructor(indexPath: string) {
    this.indexPath = indexPath;
  }

  public getIndexPath(): string {
    return this.indexPath;
  }

  public load(): CatalogIndex | null {
    if (!fs.existsSync(this.indexPath)) return null;
    const raw = fs.readFileSync(this.indexPath, 'utf8');
    return JSON.parse(raw) as CatalogIndex;
  }

  public save(index: CatalogIndex): void {
    fs.mkdirSync(path.dirname(this.indexPath), { recursive: true });
    const tmp = `${this.indexPath}.tmp-${process.pid}-${Date.now()}`;
    fs.writeFileSync(tmp, JSON.stringify(index, null, 2) + '\n', 'utf8');
    fs.renameSync(tmp, this.indexPath);
  }

  public buildFromSkills(skills: SkillMetadata[]): CatalogIndex {
    const now = new Date().toISOString();
    const entries: CatalogIndexEntry[] = skills
      .slice()
      .sort((a, b) => a.id.localeCompare(b.id))
      .map((s) => ({
        id: s.id,
        name: s.name,
        description: s.description,
        category: s.tags[0] ?? 'general',
        tags: s.tags,
        triggers: [],
        path: s.path ?? '',
        sha256: computeSha256(`${s.id}:${s.name}:${s.description}`),
        indexed_at: now,
      }));
    return {
      schema_version: '1.0.0',
      generated_at: now,
      total_skills: entries.length,
      entries,
    };
  }

  public stats(): CatalogStats {
    const loaded = this.load();
    if (!loaded) {
      return {
        total_skills: 0,
        categories: {},
        index_path: this.indexPath,
        exists: false,
      };
    }
    const categories: Record<string, number> = {};
    for (const entry of loaded.entries) {
      const cat = entry.category || 'general';
      categories[cat] = (categories[cat] ?? 0) + 1;
    }
    return {
      total_skills: loaded.total_skills,
      categories,
      index_path: this.indexPath,
      exists: true,
    };
  }
}

export class SkillsDirectoryRegistry {
  private readonly resolver = new DirectoryResolver();

  public syncAndIndex(rootDir: string, _skillsDir?: string, cataloguePath?: string): CatalogIndex {
    const local = new LocalRegistry(rootDir);
    const skills = local.getAllSkills();
    const indexPath = this.resolver.resolveCatalogueIndexPath(rootDir, cataloguePath);
    const store = new CatalogueStore(indexPath);
    const index = store.buildFromSkills(skills);
    store.save(index);
    return index;
  }
}

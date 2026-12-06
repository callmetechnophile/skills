import fs from 'node:fs';
import path from 'node:path';
import {
  CliConfigOverrides,
  SkillRouterConfig,
  loadConfigWithPrecedence,
} from '../config/index.js';
import { LocalRegistry, SkillMetadata, parseFrontmatter } from '../skill-registry/index.js';
import { IssueAnalysis, IssueSorter } from '../issue-analyzer/index.js';
import { HybridRanker, SearchResult } from '../skill-ranking/index.js';
import { ActivationEngine, ActivationReport } from '../skill-activation/index.js';
import { AgentOrchestrator, ExecutionPlan } from '../agent-orchestrator/index.js';
import {
  CatalogIndex,
  CatalogStats,
  CatalogueStore,
  DirectoryResolver,
  SkillsDirectoryRegistry,
} from '../skill-discovery/index.js';
import { InstalledTracker } from '../skill-lifecycle/index.js';
import { getAdapter } from '../runtime-adapters/index.js';

export interface RouteResult {
  mandatory_first_skill: string;
  triage: IssueAnalysis;
  routing: SearchResult;
  activation: ActivationReport;
  execution_plan: ExecutionPlan | null;
}

export class SkillRouter {
  public readonly rootDir: string;
  public readonly config: SkillRouterConfig;
  public readonly configPath: string | null;
  private readonly resolver = new DirectoryResolver();
  private readonly sorter = new IssueSorter();
  private readonly ranker = new HybridRanker();
  private readonly activator = new ActivationEngine();
  private readonly orchestrator = new AgentOrchestrator();

  constructor(options: {
    rootDir?: string;
    configPath?: string;
    overrides?: CliConfigOverrides;
  } = {}) {
    this.rootDir = path.resolve(options.rootDir ?? process.cwd());
    const loaded = loadConfigWithPrecedence(this.rootDir, options.configPath, options.overrides);
    this.config = loaded.config;
    this.configPath = loaded.configPath;
  }

  public getSkillsDir(): string {
    return this.resolver.resolveSkillsDir(this.rootDir, this.config.skills.directory);
  }

  public getInstallDir(): string {
    const p = this.config.skills.installedDirectory;
    return path.isAbsolute(p) ? p : path.resolve(this.rootDir, p);
  }

  public getCatalogueStore(): CatalogueStore {
    const indexPath = this.resolver.resolveCatalogueIndexPath(
      this.rootDir,
      this.config.catalogue.path,
    );
    return new CatalogueStore(indexPath);
  }

  public loadLocalSkills(): SkillMetadata[] {
    const dir = this.getSkillsDir();
    if (!fs.existsSync(dir)) return [];
    const scoped = new LocalRegistry(this.rootDir).getAllSkills();
    if (scoped.length > 0) return scoped;
    // Also support flat skills/<id>/SKILL.md layout
    const flat: SkillMetadata[] = [];
    for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
      if (!ent.isDirectory() || ent.name === 'core' || ent.name === 'community') continue;
      const skillMd = path.join(dir, ent.name, 'SKILL.md');
      if (!fs.existsSync(skillMd)) continue;
      const raw = fs.readFileSync(skillMd, 'utf8');
      const fm = parseFrontmatter(raw);
      flat.push({
        id: ent.name,
        name: fm.name || ent.name,
        slug: ent.name,
        description: fm.description || '',
        tags: fm.tags ? fm.tags.replace(/^\[|\]$/g, '').split(',').map((t) => t.trim()).filter(Boolean) : [],
        path: skillMd,
        repository: null,
        skill_directory: ent.name,
        license: fm.license || null,
        verified: false,
        supported_agents: null,
        stars: 0,
        security_status: 'UNSCANNED',
        registry: 'local',
        source: 'local',
      });
    }
    return flat;
  }

  public sortTask(task: string, workflowPref?: string): IssueAnalysis {
    return this.sorter.sort(task, workflowPref ?? this.config.execution.workflow);
  }

  public search(query: string, limit = 5, allowAbstain = true): SearchResult {
    const skills = this.loadLocalSkills();
    return this.ranker.search(query, skills, {
      limit,
      mode: this.config.engine.retrieval,
      allowAbstain,
    });
  }

  public route(task: string, options: {
    workflow?: string;
    agent?: string;
    limit?: number;
    allowRestricted?: boolean;
  } = {}): RouteResult {
    const workflow = options.workflow ?? this.config.execution.workflow;
    const agent = options.agent ?? this.config.execution.agent;
    const triage = this.sortTask(task, workflow);
    const routing = this.search(task, options.limit ?? 5, true);

    const allSkills = new Map(this.loadLocalSkills().map((s) => [s.id, s]));
    const matchedSkills = routing.results
      .map((r) => allSkills.get(r.id))
      .filter((s): s is SkillMetadata => Boolean(s));

    const allowRestricted = options.allowRestricted ?? !this.config.security.requireTrustApproval;
    const activation = this.activator.activate(matchedSkills, allowRestricted);
    const execution_plan = this.orchestrator.plan(
      triage,
      activation,
      getAdapter(agent).id,
      this.config.execution.maxParallelTasks,
    );

    return {
      mandatory_first_skill: 'using-superpowers',
      triage,
      routing,
      activation,
      execution_plan,
    };
  }

  public inspectSkill(skillId: string): SkillMetadata | null {
    const skills = this.loadLocalSkills();
    return skills.find((s) => s.id === skillId || s.name === skillId) ?? null;
  }

  public syncAndIndexCatalog(): CatalogIndex {
    return new SkillsDirectoryRegistry().syncAndIndex(
      this.rootDir,
      this.config.skills.directory,
      this.config.catalogue.path,
    );
  }

  public catalogStats(): CatalogStats {
    return this.getCatalogueStore().stats();
  }

  public getTracker(): InstalledTracker {
    return new InstalledTracker(this.getInstallDir());
  }
}

import fs from "node:fs";
import path from "node:path";

export interface SkillRouterConfig {
  version: 1;
  runtime: { preferred: "auto" | "rust" | "node"; fallback: "error" | "none" };
  engine: { retrieval: "hybrid" | "bm25" | "ngram"; neural: "optional" | "required" | "disabled"; offline: boolean };
  catalogue: {
    path: string;
    database: string;
    registryUrl?: string;
    githubApiBase?: string;
    githubRawBase?: string;
  };
  skills: { directory: string; installedDirectory: string; modelDirectory?: string };
  security: { failClosed: boolean; requireTrustApproval: boolean; strictCompatibility: boolean };
  execution: { workflow: "auto" | "single" | "multi"; agent: string; maxParallelTasks: number };
  launch: { allowExternalExecution: boolean; defaultTimeoutMs: number; allowedExecutables: string[] };
}

export interface CliConfigOverrides {
  workflow?: string;
  agent?: string;
  noNetwork?: boolean;
}

const TOP_KEYS = new Set(["version", "runtime", "engine", "catalogue", "skills", "security", "execution", "launch"]);

export function defaultConfig(): SkillRouterConfig {
  return {
    version: 1,
    runtime: { preferred: "auto", fallback: "error" },
    engine: { retrieval: "hybrid", neural: "optional", offline: false },
    catalogue: { path: "./catalog", database: "./catalog/skills.db" },
    skills: { directory: "./skills", installedDirectory: "./.agents/skills" },
    security: { failClosed: true, requireTrustApproval: true, strictCompatibility: true },
    execution: { workflow: "auto", agent: "antigravity", maxParallelTasks: 4 },
    launch: { allowExternalExecution: false, defaultTimeoutMs: 30000, allowedExecutables: [] },
  };
}

function rejectUnknownKeys(obj: Record<string, unknown>, allowed: Set<string>, ctx: string): void {
  for (const key of Object.keys(obj)) {
    if (!allowed.has(key)) {
      throw new Error(`Unknown configuration key '${ctx}.${key}'`);
    }
  }
}

export function validateConfig(cfg: SkillRouterConfig): void {
  if (cfg.version !== 1) throw new Error(`Unsupported config version '${cfg.version}'; expected 1.`);
  if (!["auto", "rust", "node"].includes(cfg.runtime.preferred)) {
    throw new Error(`Invalid runtime.preferred '${cfg.runtime.preferred}'`);
  }
  if (!["error", "none"].includes(cfg.runtime.fallback)) {
    throw new Error(`Invalid runtime.fallback '${cfg.runtime.fallback}'`);
  }
  if (!["hybrid", "bm25", "ngram"].includes(cfg.engine.retrieval)) {
    throw new Error(`Invalid engine.retrieval '${cfg.engine.retrieval}'`);
  }
  if (!["optional", "required", "disabled"].includes(cfg.engine.neural)) {
    throw new Error(`Invalid engine.neural '${cfg.engine.neural}'`);
  }
  if (!["auto", "single", "multi"].includes(cfg.execution.workflow)) {
    throw new Error(`Invalid execution.workflow '${cfg.execution.workflow}'`);
  }
  if (!cfg.execution.agent || !cfg.execution.agent.trim()) {
    throw new Error("Invalid execution.agent: cannot be empty.");
  }
  if (!Number.isInteger(cfg.execution.maxParallelTasks) || cfg.execution.maxParallelTasks < 1 || cfg.execution.maxParallelTasks > 64) {
    throw new Error(`Invalid execution.maxParallelTasks '${cfg.execution.maxParallelTasks}'`);
  }
  if (!Number.isInteger(cfg.launch.defaultTimeoutMs) || cfg.launch.defaultTimeoutMs < 100 || cfg.launch.defaultTimeoutMs > 600000) {
    throw new Error(`Invalid launch.defaultTimeoutMs '${cfg.launch.defaultTimeoutMs}'`);
  }
}

export function parseConfigJson(raw: string): SkillRouterConfig {
  const parsed = JSON.parse(raw) as Record<string, unknown>;
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new Error("Invalid skill-router.config.json: expected object.");
  }
  rejectUnknownKeys(parsed, TOP_KEYS, "root");
  const d = defaultConfig();
  const cfg: SkillRouterConfig = {
    version: parsed.version as 1,
    runtime: { ...d.runtime, ...(isObj(parsed.runtime, "runtime", ["preferred", "fallback"])) },
    engine: { ...d.engine, ...(isObj(parsed.engine, "engine", ["retrieval", "neural", "offline"])) },
    catalogue: { ...d.catalogue, ...(isObj(parsed.catalogue, "catalogue", ["path", "database", "registryUrl", "githubApiBase", "githubRawBase"])) },
    skills: { ...d.skills, ...(isObj(parsed.skills, "skills", ["directory", "installedDirectory", "modelDirectory"])) },
    security: { ...d.security, ...(isObj(parsed.security, "security", ["failClosed", "requireTrustApproval", "strictCompatibility"])) },
    execution: { ...d.execution, ...(isObj(parsed.execution, "execution", ["workflow", "agent", "maxParallelTasks"])) },
    launch: { ...d.launch, ...(isObj(parsed.launch, "launch", ["allowExternalExecution", "defaultTimeoutMs", "allowedExecutables"])) },
  };
  validateConfig(cfg);
  return cfg;
}

function isObj<T extends object>(val: unknown, ctx: string, allowed: string[]): Partial<T> {
  if (val === undefined) return {};
  if (!val || typeof val !== "object" || Array.isArray(val)) {
    throw new Error(`Invalid section '${ctx}': expected object.`);
  }
  rejectUnknownKeys(val as Record<string, unknown>, new Set(allowed), ctx);
  return val as Partial<T>;
}

export function loadConfigWithPrecedence(
  rootDir: string,
  explicitConfig?: string,
  cliOverrides: CliConfigOverrides = {},
  env: NodeJS.ProcessEnv = process.env,
): { config: SkillRouterConfig; configPath: string | null } {
  let configPath: string | null = null;
  if (explicitConfig) {
    if (!fs.existsSync(explicitConfig) || !fs.statSync(explicitConfig).isFile()) {
      throw new Error(`Config file not found: ${explicitConfig}`);
    }
    configPath = explicitConfig;
  } else {
    const candidate = path.join(rootDir, "skill-router.config.json");
    if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) {
      configPath = candidate;
    }
  }

  const config = configPath ? parseConfigJson(fs.readFileSync(configPath, "utf8")) : defaultConfig();

  if (env.SKILL_ROUTER_MODEL_DIR?.trim()) config.skills.modelDirectory = env.SKILL_ROUTER_MODEL_DIR.trim();
  if (env.SKILL_ROUTER_REGISTRY_URL?.trim()) config.catalogue.registryUrl = env.SKILL_ROUTER_REGISTRY_URL.trim();
  if (env.SKILL_ROUTER_GITHUB_API_BASE?.trim()) config.catalogue.githubApiBase = env.SKILL_ROUTER_GITHUB_API_BASE.trim();
  if (env.SKILL_ROUTER_GITHUB_RAW_BASE?.trim()) config.catalogue.githubRawBase = env.SKILL_ROUTER_GITHUB_RAW_BASE.trim();
  if (env.SKILL_ROUTER_OFFLINE?.trim()) {
    const low = env.SKILL_ROUTER_OFFLINE.trim().toLowerCase();
    if (["1", "true", "yes"].includes(low)) config.engine.offline = true;
    else if (["0", "false", "no"].includes(low)) config.engine.offline = false;
  }
  if (env.SKILL_ROUTER_AGENT?.trim()) config.execution.agent = env.SKILL_ROUTER_AGENT.trim();
  if (env.SKILL_ROUTER_WORKFLOW?.trim()) config.execution.workflow = env.SKILL_ROUTER_WORKFLOW.trim() as "auto" | "single" | "multi";

  if (cliOverrides.workflow) config.execution.workflow = cliOverrides.workflow as "auto" | "single" | "multi";
  if (cliOverrides.agent) config.execution.agent = cliOverrides.agent;
  if (cliOverrides.noNetwork) config.engine.offline = true;

  validateConfig(config);
  return { config, configPath };
}

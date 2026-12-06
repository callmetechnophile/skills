export interface TaskComplexity {
  total_score: number;
  band: "Low" | "Medium" | "High";
  domain_count: number;
  word_count: number;
}

export interface NormalizedTask {
  raw: string;
  normalized: string;
  intent: string;
  domains: string[];
  complexity: TaskComplexity;
}

const DOMAIN_KEYWORDS: Record<string, string[]> = {
  frontend: ["react", "ui", "frontend", "css", "html", "vue", "angular", "tailwind", "nextjs", "page", "component"],
  backend: ["api", "backend", "server", "express", "fastapi", "rust", "node", "endpoint", "graphql", "grpc"],
  database: ["sql", "postgres", "sqlite", "database", "migration", "schema", "fts5", "redis", "mongo"],
  auth: ["auth", "login", "oauth", "jwt", "rbac", "session", "clerk", "security"],
  devops: ["docker", "kubernetes", "k8s", "ci", "cd", "deploy", "terraform", "github actions"],
  testing: ["test", "testing", "jest", "vitest", "pytest", "benchmark", "audit", "verify"],
};

export class TaskNormalizer {
  normalize(task: string): NormalizedTask {
    const trimmed = task.trim();
    if (!trimmed) throw new Error("Provide a non-empty task.");
    const lower = trimmed.toLowerCase();
    const words = lower.split(/\s+/).filter(Boolean);
    const domains: string[] = [];
    for (const [domain, kws] of Object.entries(DOMAIN_KEYWORDS)) {
      if (kws.some((kw) => lower.includes(kw))) domains.push(domain);
    }
    if (domains.length === 0) domains.push("general");

    let intent = "general";
    if (/\b(fix|debug|bug|error|patch)\b/.test(lower)) intent = "fix";
    else if (/\b(build|create|implement|add|scaffold)\b/.test(lower)) intent = "build";
    else if (/\b(test|audit|verify|review|benchmark)\b/.test(lower)) intent = "verify";
    else if (/\b(deploy|release|publish|package)\b/.test(lower)) intent = "deploy";

    let score = Math.min(10, domains.length * 2 + (words.length >= 12 ? 2 : words.length >= 6 ? 1 : 0));
    if (/\b(full-stack|multi-agent|architecture|orchestrate)\b/.test(lower)) score = Math.max(score, 6);
    const band: "Low" | "Medium" | "High" = score >= 6 ? "High" : score >= 4 ? "Medium" : "Low";

    return {
      raw: trimmed,
      normalized: lower,
      intent,
      domains,
      complexity: { total_score: score, band, domain_count: domains.length, word_count: words.length },
    };
  }
}

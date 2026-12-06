export interface AdapterSpec {
  id: string;
  name: string;
  skills_dir: string;
  supports_parallel: boolean;
}

const ADAPTERS: Record<string, AdapterSpec> = {
  antigravity: {
    id: 'antigravity',
    name: 'Antigravity',
    skills_dir: '.agents/skills',
    supports_parallel: true,
  },
  claude: {
    id: 'claude',
    name: 'Claude Code',
    skills_dir: '.claude/skills',
    supports_parallel: true,
  },
  codex: {
    id: 'codex',
    name: 'OpenAI Codex',
    skills_dir: '.codex/skills',
    supports_parallel: true,
  },
  opencode: {
    id: 'opencode',
    name: 'OpenCode',
    skills_dir: '.opencode/skills',
    supports_parallel: false,
  },
  openclaw: {
    id: 'openclaw',
    name: 'OpenClaw',
    skills_dir: '.openclaw/skills',
    supports_parallel: false,
  },
};

export function getAdapter(agentName: string): AdapterSpec {
  const key = agentName.toLowerCase();
  return ADAPTERS[key] ?? {
    id: key,
    name: agentName,
    skills_dir: '.agents/skills',
    supports_parallel: true,
  };
}

export function listAdapters(): AdapterSpec[] {
  return Object.values(ADAPTERS);
}

#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import {
  CliConfigOverrides,
  loadConfigWithPrecedence,
  parseConfigJson,
  validateConfig,
} from '../config/index.js';
import { SkillRouter } from '../core/index.js';
import { executeExternalBundle } from '../execution-engine/index.js';
import { TrustScanner } from '../skill-security/index.js';

const PACKAGE_VERSION = '1.0.0-rc.1';

interface ParsedArgs {
  root?: string;
  config?: string;
  json: boolean;
  workflow?: string;
  agent?: string;
  noNetwork: boolean;
  help: boolean;
  version: boolean;
  command?: string;
  positionals: string[];
  flags: Record<string, string | boolean>;
}

function parseCliArgs(argv: string[]): ParsedArgs {
  const result: ParsedArgs = {
    json: false,
    noNetwork: false,
    help: false,
    version: false,
    positionals: [],
    flags: {},
  };

  let i = 0;
  while (i < argv.length) {
    const arg = argv[i];
    if (arg === '--help' || arg === '-h') {
      result.help = true;
    } else if (arg === '--version' || arg === '-V') {
      result.version = true;
    } else if (arg === '--json') {
      result.json = true;
    } else if (arg === '--no-network') {
      result.noNetwork = true;
    } else if (arg === '--root' && i + 1 < argv.length) {
      result.root = argv[++i];
    } else if (arg === '--config' && i + 1 < argv.length) {
      result.config = argv[++i];
    } else if (arg === '--workflow' && i + 1 < argv.length) {
      result.workflow = argv[++i];
    } else if (arg === '--agent' && i + 1 < argv.length) {
      result.agent = argv[++i];
    } else if (arg === '--authorize') {
      result.flags.authorize = true;
    } else if (arg === '--allow-abstain') {
      result.flags.allowAbstain = true;
    } else if (arg === '--limit' && i + 1 < argv.length) {
      result.flags.limit = argv[++i];
    } else if (arg === '--timeout-ms' && i + 1 < argv.length) {
      result.flags.timeoutMs = argv[++i];
    } else if (arg === '--cwd' && i + 1 < argv.length) {
      result.flags.cwd = argv[++i];
    } else if (arg === '--') {
      result.positionals.push(...argv.slice(i + 1));
      break;
    } else if (arg.startsWith('-')) {
      throw new Error(`Unknown flag: ${arg}`);
    } else if (!result.command) {
      result.command = arg;
    } else {
      result.positionals.push(arg);
    }
    i++;
  }

  return result;
}

function printOutput(data: unknown, asJson: boolean): void {
  if (asJson) {
    process.stdout.write(JSON.stringify(data, null, 2) + '\n');
  } else if (typeof data === 'string') {
    process.stdout.write(data + '\n');
  } else {
    process.stdout.write(JSON.stringify(data, null, 2) + '\n');
  }
}

function main(): number {
  let parsed: ParsedArgs;
  try {
    parsed = parseCliArgs(process.argv.slice(2));
  } catch (err) {
    process.stderr.write(`Usage error: ${(err as Error).message}\n`);
    return 2;
  }

  if (parsed.version) {
    process.stdout.write(`skill-router ${PACKAGE_VERSION} (node)\n`);
    return 0;
  }

  if (parsed.help || !parsed.command) {
    process.stdout.write(
      `skill-router ${PACKAGE_VERSION} (Node.js native runtime)\n` +
      `Usage: skill-router [GLOBAL FLAGS] <COMMAND> [ARGS]\n\n` +
      `Global Flags:\n` +
      `  --root <DIR>       Workspace root directory\n` +
      `  --config <FILE>    Path to skill-router.config.json\n` +
      `  --json             Output structured JSON\n` +
      `  --workflow <MODE>  Workflow mode (auto|single-agent|multi-agent|sequential)\n` +
      `  --agent <NAME>     Target agent adapter\n` +
      `  --no-network       Enforce offline mode\n\n` +
      `Commands: sort, route, find, inspect, sync-catalog, index, search, catalog-stats,\n` +
      `          model-info, model-verify, model-install, install-skill, remove-skill,\n` +
      `          list-skills, verify-skills, recover, check-updates, doctor, config, launch\n`,
    );
    return 0;
  }

  const rootDir = path.resolve(parsed.root ?? process.cwd());
  const overrides: CliConfigOverrides = {
    workflow: parsed.workflow,
    agent: parsed.agent,
    noNetwork: parsed.noNetwork ? true : undefined,
  };

  try {
    const router = new SkillRouter({
      rootDir,
      configPath: parsed.config,
      overrides,
    });

    switch (parsed.command) {
      case 'sort': {
        const task = parsed.positionals.join(' ').trim();
        if (!task) {
          process.stderr.write('Usage error: sort requires <TASK>\n');
          return 2;
        }
        printOutput(router.sortTask(task, parsed.workflow), parsed.json);
        return 0;
      }

      case 'route': {
        const task = parsed.positionals.join(' ').trim();
        if (!task) {
          process.stderr.write('Usage error: route requires <TASK>\n');
          return 2;
        }
        const limit = parsed.flags.limit ? Number(parsed.flags.limit) : 5;
        printOutput(router.route(task, { workflow: parsed.workflow, agent: parsed.agent, limit }), parsed.json);
        return 0;
      }

      case 'find':
      case 'search': {
        const query = parsed.positionals.join(' ').trim();
        if (!query) {
          process.stderr.write(`Usage error: ${parsed.command} requires <QUERY>\n`);
          return 2;
        }
        const limit = parsed.flags.limit ? Number(parsed.flags.limit) : 5;
        printOutput(router.search(query, limit, true), parsed.json);
        return 0;
      }

      case 'inspect': {
        const skillId = parsed.positionals[0];
        if (!skillId) {
          process.stderr.write('Usage error: inspect requires <SKILL_ID>\n');
          return 2;
        }
        const skill = router.inspectSkill(skillId);
        if (!skill) {
          process.stderr.write(`Skill not found: ${skillId}\n`);
          return 1;
        }
        const scanner = new TrustScanner();
        const content = skill.path && fs.existsSync(skill.path)
          ? fs.readFileSync(skill.path, 'utf8')
          : `${skill.name}\n${skill.description}`;
        const assessment = scanner.scan(content, skill);
        printOutput({ skill, security: assessment }, parsed.json);
        return 0;
      }

      case 'sync-catalog':
      case 'index': {
        const index = router.syncAndIndexCatalog();
        printOutput({
          status: 'ok',
          total_skills: index.total_skills,
          index_path: router.getCatalogueStore().getIndexPath(),
        }, parsed.json);
        return 0;
      }

      case 'catalog-stats': {
        printOutput(router.catalogStats(), parsed.json);
        return 0;
      }

      case 'model-info': {
        printOutput({
          runtime: 'node',
          neural_supported: false,
          provider: 'trigram-hash-v1',
          fallback_used: true,
          note: 'Node.js distribution uses deterministic lexical+trigram fallback; ONNX neural embeddings are unsupported in Node.js.',
        }, parsed.json);
        return 0;
      }

      case 'model-verify': {
        printOutput({
          runtime: 'node',
          verified: false,
          reason: 'ONNX neural model verification is unsupported in Node.js distribution',
        }, parsed.json);
        return 0;
      }

      case 'model-install': {
        if (router.config.engine.offline || parsed.noNetwork) {
          process.stderr.write('model-install blocked in offline/--no-network mode\n');
          return 1;
        }
        printOutput({
          runtime: 'node',
          installed: false,
          reason: 'ONNX neural model installation is unsupported in Node.js distribution',
        }, parsed.json);
        return 0;
      }

      case 'install-skill': {
        const [sourceDir, skillId] = parsed.positionals;
        if (!sourceDir) {
          process.stderr.write('Usage error: install-skill requires <SOURCE_DIR> [SKILL_ID]\n');
          return 2;
        }
        const resolvedId = skillId ?? path.basename(path.resolve(sourceDir));
        const entry = router.getTracker().installSkill(sourceDir, resolvedId);
        printOutput(entry, parsed.json);
        return 0;
      }

      case 'remove-skill': {
        const [skillId] = parsed.positionals;
        if (!skillId) {
          process.stderr.write('Usage error: remove-skill requires <SKILL_ID>\n');
          return 2;
        }
        const removed = router.getTracker().removeSkill(skillId);
        printOutput({ removed, id: skillId }, parsed.json);
        return removed ? 0 : 1;
      }

      case 'list-skills': {
        printOutput({ skills: router.getTracker().listSkills() }, parsed.json);
        return 0;
      }

      case 'verify-skills': {
        const res = router.getTracker().verifySkills();
        printOutput(res, parsed.json);
        return res.valid ? 0 : 1;
      }

      case 'recover': {
        printOutput(router.getTracker().recover(), parsed.json);
        return 0;
      }

      case 'check-updates': {
        if (router.config.engine.offline || parsed.noNetwork) {
          printOutput({ status: 'skipped', reason: 'offline mode' }, parsed.json);
          return 0;
        }
        printOutput({
          current_version: PACKAGE_VERSION,
          status: 'up-to-date',
        }, parsed.json);
        return 0;
      }

      case 'doctor': {
        const skillsDir = router.getSkillsDir();
        const stats = router.catalogStats();
        const verify = router.getTracker().verifySkills();
        printOutput({
          runtime: 'node',
          node_version: process.version,
          package_version: PACKAGE_VERSION,
          root_dir: rootDir,
          skills_dir: skillsDir,
          skills_dir_exists: fs.existsSync(skillsDir),
          catalogue: stats,
          installed_skills_valid: verify.valid,
          neural_parity: false,
        }, parsed.json);
        return 0;
      }

      case 'config': {
        const sub = parsed.positionals[0] ?? 'show';
        if (sub === 'validate') {
          const targetPath = parsed.positionals[1] ?? parsed.config ?? path.join(rootDir, 'skill-router.config.json');
          if (fs.existsSync(targetPath)) {
            const raw = fs.readFileSync(targetPath, 'utf8');
            const cfg = parseConfigJson(raw);
            printOutput({ valid: true, path: targetPath, config: cfg }, parsed.json);
          } else {
            const { config } = loadConfigWithPrecedence(rootDir, parsed.config, overrides);
            validateConfig(config);
            printOutput({ valid: true, path: null, config }, parsed.json);
          }
          return 0;
        }
        if (sub === 'show') {
          printOutput(router.config, parsed.json);
          return 0;
        }
        process.stderr.write(`Usage error: unknown config subcommand '${sub}'\n`);
        return 2;
      }

      case 'launch': {
        const executable = parsed.positionals[0];
        if (!executable) {
          process.stderr.write('Usage error: launch requires <EXECUTABLE> [-- <ARGS>...]\n');
          return 2;
        }
        const args = parsed.positionals.slice(1);
        const res = executeExternalBundle(
          {
            executable,
            args,
            workingDir: typeof parsed.flags.cwd === 'string' ? parsed.flags.cwd : rootDir,
            timeoutMs: parsed.flags.timeoutMs ? Number(parsed.flags.timeoutMs) : undefined,
            authorize: Boolean(parsed.flags.authorize),
          },
          router.config,
        );
        printOutput(res, parsed.json);
        return res.exit_code;
      }

      default:
        process.stderr.write(`Usage error: unknown command '${parsed.command}'\n`);
        return 2;
    }
  } catch (err) {
    process.stderr.write(`Error: ${(err as Error).message}\n`);
    return 1;
  }
}

process.exitCode = main();

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';

const repoRoot = path.resolve(import.meta.dirname, '..');
const fixtures = JSON.parse(
  fs.readFileSync(path.join(repoRoot, 'spec/fixtures/conformance-fixtures.json'), 'utf8'),
);
const cliContract = JSON.parse(
  fs.readFileSync(path.join(repoRoot, 'spec/commands/cli-contract.json'), 'utf8'),
);

const rustBinCandidates = [
  path.join(repoRoot, 'target/release/skill-router.exe'),
  path.join(repoRoot, 'target/release/skill-router'),
  path.join(repoRoot, 'target/debug/skill-router.exe'),
  path.join(repoRoot, 'target/debug/skill-router'),
];
const rustBin = rustBinCandidates.find((p) => fs.existsSync(p));
const nodeCli = path.join(repoRoot, 'node/dist/cli/index.js');

assert.ok(fs.existsSync(nodeCli), `Node CLI not built at ${nodeCli}`);
assert.ok(rustBin, `Rust binary not found in ${rustBinCandidates.join(', ')}`);

function runJson(bin, baseArgs, cmdArgs) {
  const out = execFileSync(bin, [...baseArgs, ...cmdArgs], {
    cwd: repoRoot,
    encoding: 'utf8',
    timeout: 30000,
  });
  return JSON.parse(out);
}

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'sr-conformance-'));
try {
  // 1. Validate config schema fixture on both runtimes
  const cfgPath = path.join(tmpDir, 'skill-router.config.json');
  fs.writeFileSync(cfgPath, JSON.stringify(fixtures.config_valid, null, 2));

  const rustCfg = runJson(rustBin, ['--root', repoRoot, '--config', cfgPath, '--json'], ['config', 'validate']);
  const nodeCfg = runJson(process.execPath, [nodeCli, '--root', repoRoot, '--config', cfgPath, '--json'], ['config', 'validate']);
  assert.equal(rustCfg.valid, true, 'Rust config validate failed');
  assert.equal(nodeCfg.valid, true, 'Node config validate failed');

  // 2. Task complexity & workflow parity
  for (const t of fixtures.tasks) {
    const rustSort = runJson(rustBin, ['--root', repoRoot, '--json'], ['sort', t.input]);
    const nodeSort = runJson(process.execPath, [nodeCli, '--root', repoRoot, '--json'], ['sort', t.input]);
    const rustScore = rustSort.complexity?.total_score ?? rustSort.complexity_score;
    const nodeScore = nodeSort.complexity?.total_score ?? nodeSort.complexity_score;
    assert.ok(rustScore >= t.min_complexity && rustScore <= t.max_complexity,
      `Rust complexity out of range for "${t.input}": ${rustScore}`);
    assert.ok(nodeScore >= t.min_complexity && nodeScore <= t.max_complexity,
      `Node complexity out of range for "${t.input}": ${nodeScore}`);
    assert.equal(nodeSort.workflow, t.expected_workflow);
  }

  // 3. Search & abstention parity on deterministic temporary corpus
  const pgSkillDir = path.join(tmpDir, 'skills', 'core', 'postgres-tuning');
  const gitSkillDir = path.join(tmpDir, 'skills', 'core', 'git-workflow');
  fs.mkdirSync(pgSkillDir, { recursive: true });
  fs.mkdirSync(gitSkillDir, { recursive: true });
  fs.writeFileSync(
    path.join(pgSkillDir, 'SKILL.md'),
    '---\nname: postgres-tuning\ndescription: Postgres query optimization, EXPLAIN ANALYZE, and index tuning\ntags: [postgres, sql, optimization]\n---\nUse EXPLAIN ANALYZE to optimize Postgres queries.',
  );
  fs.writeFileSync(
    path.join(gitSkillDir, 'SKILL.md'),
    '---\nname: git-workflow\ndescription: Git branching, rebasing, and pull request workflows\ntags: [git, vcs]\n---\nManage Git branches cleanly.',
  );

  // Index the exact same temporary corpus in both runtimes
  runJson(rustBin, ['--root', tmpDir, '--no-network', '--json'], ['index']);
  runJson(process.execPath, [nodeCli, '--root', tmpDir, '--no-network', '--json'], ['index']);

  for (const sc of fixtures.search_cases) {
    const rustSearch = runJson(rustBin, ['--root', tmpDir, '--no-network', '--json'], ['search', sc.query]);
    const nodeSearch = runJson(process.execPath, [nodeCli, '--root', tmpDir, '--no-network', '--json'], ['search', sc.query]);

    assert.equal(rustSearch.abstained, sc.expect_abstained, `Rust abstention mismatch for "${sc.query}"`);
    assert.equal(nodeSearch.abstained, sc.expect_abstained, `Node abstention mismatch for "${sc.query}"`);
    if (sc.min_confidence !== undefined) {
      assert.ok(rustSearch.top_confidence >= sc.min_confidence, `Rust confidence too low: ${rustSearch.top_confidence}`);
      assert.ok(nodeSearch.top_confidence >= sc.min_confidence, `Node confidence too low: ${nodeSearch.top_confidence}`);
    }
    if (sc.max_confidence !== undefined) {
      assert.ok(rustSearch.top_confidence <= sc.max_confidence, `Rust confidence too high: ${rustSearch.top_confidence}`);
      assert.ok(nodeSearch.top_confidence <= sc.max_confidence, `Node confidence too high: ${nodeSearch.top_confidence}`);
    }
  }

  // 4. Version parity
  const rustVer = execFileSync(rustBin, ['--version'], { encoding: 'utf8' }).trim();
  const nodeVer = execFileSync(process.execPath, [nodeCli, '--version'], { encoding: 'utf8' }).trim();
  assert.ok(rustVer.includes(cliContract.package_version), `Rust version mismatch: ${rustVer}`);
  assert.ok(nodeVer.includes(cliContract.package_version), `Node version mismatch: ${nodeVer}`);

  console.log('CONFORMANCE PASSED:', {
    rustBin: path.basename(rustBin),
    nodeCli: path.relative(repoRoot, nodeCli),
    version: cliContract.package_version,
    tasks_checked: fixtures.tasks.length,
    search_cases_checked: fixtures.search_cases.length,
  });
} finally {
  fs.rmSync(tmpDir, { recursive: true, force: true });
}

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const repoRoot = path.resolve(import.meta.dirname, '..');
const ledgerPath = path.join(repoRoot, 'target', 'publish-ledger.json');

// Strict topological publication order: leaves -> core -> public facade/CLI
export const PUBLISH_ORDER = [
  { name: 'skill-router-task-intelligence', manifest: 'crates/task-intelligence/Cargo.toml', leaf: true },
  { name: 'skill-router-skill-registry', manifest: 'crates/skill-registry/Cargo.toml', leaf: true },
  { name: 'skill-router-runtime-adapters', manifest: 'crates/runtime-adapters/Cargo.toml', leaf: true },
  { name: 'skill-router-issue-analyzer', manifest: 'crates/issue-analyzer/Cargo.toml', leaf: false },
  { name: 'skill-router-skill-discovery', manifest: 'crates/skill-discovery/Cargo.toml', leaf: false },
  { name: 'skill-router-skill-ranking', manifest: 'crates/skill-ranking/Cargo.toml', leaf: false },
  { name: 'skill-router-skill-security', manifest: 'crates/skill-security/Cargo.toml', leaf: false },
  { name: 'skill-router-skill-activation', manifest: 'crates/skill-activation/Cargo.toml', leaf: false },
  { name: 'skill-router-agent-orchestrator', manifest: 'crates/agent-orchestrator/Cargo.toml', leaf: false },
  { name: 'skill-router-skill-lifecycle', manifest: 'crates/skill-lifecycle/Cargo.toml', leaf: false },
  { name: 'skill-router-execution-engine', manifest: 'crates/execution-engine/Cargo.toml', leaf: false },
  { name: 'skill-router-core', manifest: 'crates/router-core/Cargo.toml', leaf: false },
  { name: 'skill-router', manifest: 'crates/router-cli/Cargo.toml', leaf: false },
];

const args = new Set(process.argv.slice(2));
const doPublish = args.has('--publish');
const simulatePublish = args.has('--simulate-publish');
const allowDirty = args.has('--allow-dirty');
const toolchainArg = process.env.RUSTUP_TOOLCHAIN ? [`+${process.env.RUSTUP_TOOLCHAIN}`] : [];

function runCargo(cargoArgs, capture = false) {
  return execFileSync('cargo', [...toolchainArg, ...cargoArgs], {
    cwd: repoRoot,
    stdio: capture ? ['ignore', 'pipe', 'inherit'] : 'inherit',
    encoding: capture ? 'utf8' : undefined,
    shell: false,
  });
}

function detectCargoAuth() {
  const hasEnvToken = Boolean(process.env.CARGO_REGISTRY_TOKEN && process.env.CARGO_REGISTRY_TOKEN.trim().length > 0);
  const cargoHome = process.env.CARGO_HOME && process.env.CARGO_HOME.trim()
    ? process.env.CARGO_HOME.trim()
    : path.join(os.homedir(), '.cargo');
  const credToml = path.join(cargoHome, 'credentials.toml');
  const credLegacy = path.join(cargoHome, 'credentials');
  const hasCredFile = fs.existsSync(credToml) || fs.existsSync(credLegacy);
  return {
    configured: hasEnvToken || hasCredFile,
    source: hasEnvToken ? 'CARGO_REGISTRY_TOKEN' : (hasCredFile ? 'cargo-credentials-file' : 'none'),
  };
}

function loadLedger(version) {
  if (!fs.existsSync(ledgerPath)) {
    return { version, updated_at: new Date().toISOString(), crates: {} };
  }
  const parsed = JSON.parse(fs.readFileSync(ledgerPath, 'utf8'));
  if (parsed.version !== version) {
    return { version, updated_at: new Date().toISOString(), crates: {} };
  }
  return parsed;
}

function saveLedger(ledger) {
  fs.mkdirSync(path.dirname(ledgerPath), { recursive: true });
  ledger.updated_at = new Date().toISOString();
  const tmp = `${ledgerPath}.tmp-${process.pid}`;
  fs.writeFileSync(tmp, JSON.stringify(ledger, null, 2) + '\n', 'utf8');
  fs.renameSync(tmp, ledgerPath);
}

async function fetchCratesIoVersionState(crateName, targetVersion) {
  const url = `https://crates.io/api/v1/crates/${encodeURIComponent(crateName)}`;
  const res = await fetch(url, { headers: { 'User-Agent': 'skill-router-release/1.0' } });
  if (res.status === 404) {
    return { crateExists: false, matchingVersionExists: false, versions: [] };
  }
  if (!res.ok) {
    throw new Error(`crates.io API returned HTTP ${res.status} for ${crateName}`);
  }
  const body = await res.json();
  const versions = Array.isArray(body?.versions) ? body.versions.map((v) => v.num) : [];
  return {
    crateExists: true,
    matchingVersionExists: versions.includes(targetVersion),
    versions,
  };
}

async function waitForCratesIoPropagation(crateName, version, maxAttempts = 24, delayMs = 5000) {
  const url = `https://crates.io/api/v1/crates/${encodeURIComponent(crateName)}/${encodeURIComponent(version)}`;
  for (let attempt = 1; attempt <= maxAttempts; attempt++) {
    try {
      const res = await fetch(url, {
        headers: { 'User-Agent': 'skill-router-release/1.0' },
      });
      if (res.ok) {
        const body = await res.json();
        if (body?.version?.num === version) {
          console.log(`  Verified ${crateName}@${version} propagated to crates.io (attempt ${attempt}/${maxAttempts}).`);
          return;
        }
      }
    } catch {
      // Transient network error while polling; retry until maxAttempts
    }
    if (attempt < maxAttempts) {
      await new Promise((r) => setTimeout(r, delayMs));
    }
  }
  throw new Error(`Timed out waiting for ${crateName}@${version} to propagate on crates.io.`);
}

async function main() {
  const rootCargo = fs.readFileSync(path.join(repoRoot, 'Cargo.toml'), 'utf8');
  const versionMatch = rootCargo.match(/^version\s*=\s*"([^"]+)"/m);
  const workspaceVersion = versionMatch ? versionMatch[1] : null;
  if (!workspaceVersion) {
    throw new Error('Could not determine workspace.package.version from Cargo.toml');
  }

  const auth = detectCargoAuth();
  console.log(`Validated workspace version: ${workspaceVersion}`);
  console.log(`Cargo auth detected: ${auth.configured} (source: ${auth.source})`);

  for (const crate of PUBLISH_ORDER) {
    const fullManifest = path.join(repoRoot, crate.manifest);
    const content = fs.readFileSync(fullManifest, 'utf8');
    if (!new RegExp(`^name\\s*=\\s*"${crate.name}"`, 'm').test(content)) {
      throw new Error(`Manifest ${crate.manifest} does not declare name = "${crate.name}"`);
    }
    if (/^publish\s*=\s*false/m.test(content)) {
      throw new Error(`Manifest ${crate.manifest} still has publish = false`);
    }
  }

  if (doPublish && !auth.configured) {
    throw new Error(
      'Refusing to run --publish: neither CARGO_REGISTRY_TOKEN nor Cargo credentials (~/.cargo/credentials.toml) is configured.',
    );
  }

  // Validate packaged file lists for every crate and ensure no .env or credential files are packaged
  for (let i = 0; i < PUBLISH_ORDER.length; i++) {
    const crate = PUBLISH_ORDER[i];
    console.log(`\n[${i + 1}/${PUBLISH_ORDER.length}] Listing ${crate.name} (${crate.manifest})...`);
    const listArgs = ['package', '--list', '--locked', '--manifest-path', crate.manifest];
    if (allowDirty) listArgs.push('--allow-dirty');
    const listed = runCargo(listArgs, true);
    process.stdout.write(listed);
    for (const line of listed.split(/\r?\n/)) {
      const trimmed = line.trim();
      if (!trimmed) continue;
      if (trimmed === '.env' || (trimmed.startsWith('.env.') && trimmed !== '.env.example') || /credentials/i.test(trimmed)) {
        throw new Error(`Blocked sensitive file in package list for ${crate.name}: ${trimmed}`);
      }
    }
  }

  console.log('\nRunning full workspace cargo publish --workspace --dry-run --locked...');
  const dryRunArgs = ['publish', '--workspace', '--dry-run', '--locked'];
  if (allowDirty) dryRunArgs.push('--allow-dirty');
  runCargo(dryRunArgs);

  if (simulatePublish) {
    console.log('\nSimulated topological publication order (no uploads performed):');
    PUBLISH_ORDER.forEach((c, idx) => console.log(`  ${idx + 1}. ${c.name}@${workspaceVersion} -> wait crates.io propagation`));
    return;
  }

  if (!doPublish) {
    console.log(`\nAll ${PUBLISH_ORDER.length} crates passed cargo publish --workspace --dry-run validation.`);
    return;
  }

  const ledger = loadLedger(workspaceVersion);
  const published = [];
  try {
    for (let i = 0; i < PUBLISH_ORDER.length; i++) {
      const crate = PUBLISH_ORDER[i];
      const regState = await fetchCratesIoVersionState(crate.name, workspaceVersion);
      if (regState.matchingVersionExists) {
        console.log(`\n[${i + 1}/${PUBLISH_ORDER.length}] Skipping ${crate.name}@${workspaceVersion} (already published on crates.io).`);
        ledger.crates[crate.name] = { status: 'published', resumed: true, timestamp: new Date().toISOString() };
        saveLedger(ledger);
        published.push(`${crate.name}@${workspaceVersion}`);
        continue;
      }

      console.log(`\n[${i + 1}/${PUBLISH_ORDER.length}] Publishing ${crate.name}@${workspaceVersion} to crates.io...`);
      runCargo(['publish', '--locked', '--manifest-path', crate.manifest]);
      ledger.crates[crate.name] = { status: 'published', resumed: false, timestamp: new Date().toISOString() };
      saveLedger(ledger);
      published.push(`${crate.name}@${workspaceVersion}`);

      if (i < PUBLISH_ORDER.length - 1) {
        await waitForCratesIoPropagation(crate.name, workspaceVersion);
      }
    }
    console.log('\nSuccessfully published all crates:', published);
  } catch (err) {
    saveLedger(ledger);
    console.error('\nPublication stopped due to error:', err instanceof Error ? err.message : String(err));
    console.error('Durable ledger saved at:', ledgerPath);
    console.error('Crates published so far:', published.length > 0 ? published : 'none');
    console.error('To resume safely from the next unpublished crate, re-run: node scripts/publish-crates.mjs --publish');
    process.exitCode = 1;
  }
}

main();

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const repoRoot = path.resolve(import.meta.dirname, '..');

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
const allowDirty = args.has('--allow-dirty');
const toolchainArg = process.env.RUSTUP_TOOLCHAIN ? [`+${process.env.RUSTUP_TOOLCHAIN}`] : [];

function runCargo(cargoArgs) {
  execFileSync('cargo', [...toolchainArg, ...cargoArgs], {
    cwd: repoRoot,
    stdio: 'inherit',
    shell: false,
  });
}

// 1. Validate manifests, package names, and absence of publish = false
const rootCargo = fs.readFileSync(path.join(repoRoot, 'Cargo.toml'), 'utf8');
const versionMatch = rootCargo.match(/^version\s*=\s*"([^"]+)"/m);
const workspaceVersion = versionMatch ? versionMatch[1] : null;
if (!workspaceVersion) {
  throw new Error('Could not determine workspace.package.version from Cargo.toml');
}

console.log(`Validated workspace version: ${workspaceVersion}`);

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

if (doPublish && !process.env.CARGO_REGISTRY_TOKEN) {
  throw new Error('Refusing to run --publish without CARGO_REGISTRY_TOKEN set in environment.');
}

// 2. List packaged files for every crate in topological order
for (let i = 0; i < PUBLISH_ORDER.length; i++) {
  const crate = PUBLISH_ORDER[i];
  console.log(`\n[${i + 1}/${PUBLISH_ORDER.length}] Listing ${crate.name} (${crate.manifest})...`);
  const listArgs = ['package', '--list', '--locked', '--manifest-path', crate.manifest];
  if (allowDirty) listArgs.push('--allow-dirty');
  runCargo(listArgs);

  if (!doPublish && crate.leaf) {
    const dryArgs = ['publish', '--dry-run', '--locked', '--manifest-path', crate.manifest];
    if (allowDirty) dryArgs.push('--allow-dirty');
    runCargo(dryArgs);
  }
}

if (!doPublish) {
  console.log('\nVerifying full workspace .crate packaging together (tmp-registry)...');
  const wsArgs = ['package', '--workspace', '--locked'];
  if (allowDirty) wsArgs.push('--allow-dirty');
  runCargo(wsArgs);
  console.log(`\nAll ${PUBLISH_ORDER.length} crates passed packaging dry-run validation.`);
} else {
  for (let i = 0; i < PUBLISH_ORDER.length; i++) {
    const crate = PUBLISH_ORDER[i];
    console.log(`\n[${i + 1}/${PUBLISH_ORDER.length}] Publishing ${crate.name} to crates.io...`);
    runCargo(['publish', '--locked', '--manifest-path', crate.manifest]);
  }
}

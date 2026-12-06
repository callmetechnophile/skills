import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

const testDir = path.resolve(import.meta.dirname, '..', 'test');

function collectTests(dir) {
  const found = [];
  if (!fs.existsSync(dir)) return found;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      found.push(...collectTests(full));
    } else if (entry.isFile() && entry.name.endsWith('.test.mjs')) {
      found.push(full);
    }
  }
  return found.sort();
}

const files = collectTests(testDir);
if (files.length === 0) {
  console.error(`No *.test.mjs files found under ${testDir}`);
  process.exit(1);
}

console.log(`Discovered ${files.length} test file(s):`, files.map((f) => path.relative(path.dirname(testDir), f)));

const res = spawnSync(process.execPath, ['--test', ...files], {
  stdio: 'inherit',
  shell: false,
});

if (res.error) {
  console.error(res.error);
  process.exit(1);
}

process.exit(res.status ?? 1);

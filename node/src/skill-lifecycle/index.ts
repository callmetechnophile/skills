import fs from 'node:fs';
import path from 'node:path';
import { computeDirectorySha256 } from '../skill-registry/index.js';

export interface InstalledSkillEntry {
  id: string;
  version: string;
  sha256: string;
  install_path: string;
  installed_at: string;
  source?: string;
}

export interface InstalledLedger {
  schema_version: string;
  skills: Record<string, InstalledSkillEntry>;
}

export interface TxJournalEntry {
  tx_id: string;
  op: 'install' | 'remove';
  skill_id: string;
  staging_path?: string;
  target_path: string;
  backup_path?: string;
  state: 'prepared' | 'committed' | 'rolled_back';
  timestamp: string;
}

const WINDOWS_RESERVED = /^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(\..*)?$/i;

export function validateSkillId(skillId: string): void {
  if (!skillId || typeof skillId !== 'string') {
    throw new Error('Skill ID must be a non-empty string');
  }
  if (skillId.includes('\0') || skillId.includes('/') || skillId.includes('\\') || skillId.includes('..')) {
    throw new Error(`Unsafe skill ID rejected: ${skillId}`);
  }
  if (WINDOWS_RESERVED.test(skillId)) {
    throw new Error(`Windows reserved device name rejected: ${skillId}`);
  }
  if (!/^[a-zA-Z0-9._-]+$/.test(skillId)) {
    throw new Error(`Invalid characters in skill ID: ${skillId}`);
  }
}

export function resolveSafeTargetPath(baseDir: string, skillId: string): string {
  validateSkillId(skillId);
  const resolvedBase = path.resolve(baseDir);
  const target = path.resolve(resolvedBase, skillId);
  const rel = path.relative(resolvedBase, target);
  if (!rel || rel.startsWith('..') || path.isAbsolute(rel)) {
    throw new Error(`Path traversal rejected for skill ID: ${skillId}`);
  }
  return target;
}

export function assertNoSymlinkEscape(targetPath: string): void {
  if (!fs.existsSync(targetPath)) return;
  const stat = fs.lstatSync(targetPath);
  if (stat.isSymbolicLink()) {
    throw new Error(`Symlink target rejected: ${targetPath}`);
  }
  if (stat.isDirectory()) {
    for (const entry of fs.readdirSync(targetPath, { withFileTypes: true })) {
      const full = path.join(targetPath, entry.name);
      if (entry.isSymbolicLink()) {
        throw new Error(`Symlink entry rejected inside skill directory: ${full}`);
      }
      if (entry.isDirectory()) {
        assertNoSymlinkEscape(full);
      }
    }
  }
}

export class InstalledTracker {
  private readonly installRoot: string;
  private readonly ledgerPath: string;
  private readonly txPath: string;

  constructor(installRoot: string) {
    this.installRoot = path.resolve(installRoot);
    this.ledgerPath = path.join(this.installRoot, '.installed-skills.json');
    this.txPath = path.join(this.installRoot, '.skill-router-tx.json');
  }

  public loadLedger(): InstalledLedger {
    if (!fs.existsSync(this.ledgerPath)) {
      return { schema_version: '1.0.0', skills: {} };
    }
    return JSON.parse(fs.readFileSync(this.ledgerPath, 'utf8')) as InstalledLedger;
  }

  private saveLedger(ledger: InstalledLedger): void {
    fs.mkdirSync(this.installRoot, { recursive: true });
    const tmp = `${this.ledgerPath}.tmp-${process.pid}-${Date.now()}`;
    fs.writeFileSync(tmp, JSON.stringify(ledger, null, 2) + '\n', 'utf8');
    fs.renameSync(tmp, this.ledgerPath);
  }

  private writeTx(tx: TxJournalEntry): void {
    fs.mkdirSync(this.installRoot, { recursive: true });
    const tmp = `${this.txPath}.tmp-${process.pid}-${Date.now()}`;
    fs.writeFileSync(tmp, JSON.stringify(tx, null, 2) + '\n', 'utf8');
    fs.renameSync(tmp, this.txPath);
  }

  private clearTx(): void {
    if (fs.existsSync(this.txPath)) {
      fs.rmSync(this.txPath, { force: true });
    }
  }

  public installSkill(sourceDir: string, skillId: string, version = '1.0.0'): InstalledSkillEntry {
    const target = resolveSafeTargetPath(this.installRoot, skillId);
    const resolvedSource = path.resolve(sourceDir);
    if (!fs.existsSync(resolvedSource)) {
      throw new Error(`Skill source directory not found: ${resolvedSource}`);
    }
    assertNoSymlinkEscape(resolvedSource);

    fs.mkdirSync(this.installRoot, { recursive: true });
    const txId = `${skillId}-${Date.now()}`;
    const staging = path.join(this.installRoot, `.staging-${txId}`);
    const backup = path.join(this.installRoot, `.backup-${txId}`);

    this.writeTx({
      tx_id: txId,
      op: 'install',
      skill_id: skillId,
      staging_path: staging,
      target_path: target,
      backup_path: fs.existsSync(target) ? backup : undefined,
      state: 'prepared',
      timestamp: new Date().toISOString(),
    });

    try {
      fs.cpSync(resolvedSource, staging, { recursive: true, dereference: false });
      assertNoSymlinkEscape(staging);

      if (fs.existsSync(target)) {
        fs.renameSync(target, backup);
      }
      fs.renameSync(staging, target);
      if (fs.existsSync(backup)) {
        fs.rmSync(backup, { recursive: true, force: true });
      }

      const sha256 = computeDirectorySha256(target);
      const entry: InstalledSkillEntry = {
        id: skillId,
        version,
        sha256,
        install_path: target,
        installed_at: new Date().toISOString(),
        source: resolvedSource,
      };
      const ledger = this.loadLedger();
      ledger.skills[skillId] = entry;
      this.saveLedger(ledger);
      this.clearTx();
      return entry;
    } catch (err) {
      if (fs.existsSync(staging)) fs.rmSync(staging, { recursive: true, force: true });
      if (!fs.existsSync(target) && fs.existsSync(backup)) {
        fs.renameSync(backup, target);
      }
      this.clearTx();
      throw err;
    }
  }

  public removeSkill(skillId: string): boolean {
    const target = resolveSafeTargetPath(this.installRoot, skillId);
    const ledger = this.loadLedger();
    const existed = fs.existsSync(target) || Boolean(ledger.skills[skillId]);
    if (fs.existsSync(target)) {
      fs.rmSync(target, { recursive: true, force: true });
    }
    delete ledger.skills[skillId];
    this.saveLedger(ledger);
    return existed;
  }

  public listSkills(): InstalledSkillEntry[] {
    const ledger = this.loadLedger();
    return Object.values(ledger.skills).sort((a, b) => a.id.localeCompare(b.id));
  }

  public verifySkills(): { valid: boolean; checked: number; mismatches: Array<{ id: string; reason: string }> } {
    const ledger = this.loadLedger();
    const entries = Object.values(ledger.skills);
    const mismatches: Array<{ id: string; reason: string }> = [];

    for (const entry of entries) {
      if (!fs.existsSync(entry.install_path)) {
        mismatches.push({ id: entry.id, reason: 'missing_install_path' });
        continue;
      }
      try {
        assertNoSymlinkEscape(entry.install_path);
        const currentHash = computeDirectorySha256(entry.install_path);
        if (currentHash !== entry.sha256) {
          mismatches.push({ id: entry.id, reason: 'sha256_mismatch' });
        }
      } catch (err) {
        mismatches.push({ id: entry.id, reason: (err as Error).message });
      }
    }

    return {
      valid: mismatches.length === 0,
      checked: entries.length,
      mismatches,
    };
  }

  public recover(): { recovered: boolean; action: string } {
    if (!fs.existsSync(this.txPath)) {
      return { recovered: false, action: 'no_pending_transaction' };
    }
    const tx = JSON.parse(fs.readFileSync(this.txPath, 'utf8')) as TxJournalEntry;
    if (tx.staging_path && fs.existsSync(tx.staging_path)) {
      fs.rmSync(tx.staging_path, { recursive: true, force: true });
    }
    if (tx.backup_path && fs.existsSync(tx.backup_path) && !fs.existsSync(tx.target_path)) {
      fs.renameSync(tx.backup_path, tx.target_path);
    }
    this.clearTx();
    return { recovered: true, action: `rolled_back:${tx.tx_id}` };
  }
}

import fs from 'node:fs';
import { SkillMetadata, computeSha256 } from '../skill-registry/index.js';
import { SecurityAssessment, TrustPolicy, TrustScanner } from '../skill-security/index.js';

export interface SkillActivationRecord {
  id: string;
  sha256: string;
  approved: boolean;
  assessment: SecurityAssessment;
}

export interface ActivationReport {
  activated: SkillActivationRecord[];
  blocked: SkillActivationRecord[];
}

export class ActivationEngine {
  private readonly scanner = new TrustScanner();
  private readonly policy = new TrustPolicy();

  public activate(skills: SkillMetadata[], allowRestricted = false): ActivationReport {
    const activated: SkillActivationRecord[] = [];
    const blocked: SkillActivationRecord[] = [];

    for (const skill of skills) {
      const content = skill.path && fs.existsSync(skill.path)
        ? fs.readFileSync(skill.path, 'utf8')
        : `${skill.name}\n${skill.description}`;
      const sha256 = computeSha256(content);
      const assessment = this.scanner.scan(content, skill);
      const approved = this.policy.canActivate(assessment, allowRestricted).ok;
      const record: SkillActivationRecord = { id: skill.id, sha256, approved, assessment };
      if (approved) {
        activated.push(record);
      } else {
        blocked.push(record);
      }
    }

    return { activated, blocked };
  }
}

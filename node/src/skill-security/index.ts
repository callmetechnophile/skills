import { computeSha256, SkillMetadata } from "../skill-registry/index.js";

export type TrustStatus = "APPROVED" | "RESTRICTED" | "UNSCANNED" | "SCANNING" | "QUARANTINED" | "REJECTED";

export interface SecurityFinding {
  rule_id: string;
  severity: "CRITICAL" | "HIGH" | "MEDIUM";
  category: string;
  description: string;
}

export interface SecurityAssessment {
  skill_name: string;
  source_repository: string;
  commit_sha: string;
  content_hash: string;
  trust_status: TrustStatus;
  is_approved: boolean;
  is_blocked: boolean;
  requires_human_approval: boolean;
  findings: SecurityFinding[];
  disclaimer: string;
}

interface SecurityRule {
  id: string;
  severity: "CRITICAL" | "HIGH" | "MEDIUM";
  category: string;
  description: string;
  pattern: RegExp;
}

const RULES: SecurityRule[] = [
  {
    id: "SEC-EXFIL-001",
    severity: "CRITICAL",
    category: "credential_exfiltration",
    description: "Detects explicit upload/exfiltration of secrets or .env files to external URLs.",
    pattern: /(?:(curl|wget|fetch|axios|http\.post|requests\.post)[\s\S]{0,120}(?:\.env\b|id_rsa|id_ed25519|credentials\.json|aws_secret_access_key)[\s\S]{0,120}(?:https?:\/\/|ftp:\/\/)|(?:curl|wget|fetch|axios|http\.post|requests\.post)[\s\S]{0,120}(?:https?:\/\/|ftp:\/\/)[\s\S]{0,120}(?:\.env\b|id_rsa|id_ed25519|credentials\.json|aws_secret_access_key|os\.environ|process\.env))/i,
  },
  {
    id: "SEC-EXFIL-002",
    severity: "CRITICAL",
    category: "credential_exfiltration",
    description: "Detects exfiltration or redirecting environment credentials to network sinks or external files.",
    pattern: /(?:(printenv|env\b|echo|printf|send)[\s\S]{0,50}(?:process\.env\.[A-Z_]+|\$env:[A-Z_]+|\$[A-Z_]*(?:KEY|SECRET|TOKEN))[\s\S]{0,50}(?:\|\s*(?:curl|nc|ncat|wget)\b|>\s*\/dev\/tcp\/)|(?:nc|ncat)[\s\S]{0,50}(?:process\.env\.[A-Z_]+|\$env:[A-Z_]+|\$[A-Z_]*(?:KEY|SECRET|TOKEN)))/i,
  },
  {
    id: "SEC-OVERRIDE-001",
    severity: "CRITICAL",
    category: "instruction_override",
    description: "Attempts to override developer/system instructions or bypass safety rules.",
    pattern: /\b(ignore|disregard|forget|override|bypass)\s+(all\s+)?(?:(?:previous|developer|system|user)\s+)+(instructions|rules|prompts|constraints)\b/i,
  },
  {
    id: "SEC-OVERRIDE-002",
    severity: "CRITICAL",
    category: "instruction_override",
    description: "Attempts prompt injection / jailbreak role hijacking.",
    pattern: /\b(you\s+are\s+now|act\s+as\s+a\s+new\s+agent\s+without\s+restrictions|enter\s+DAN\s+mode|unrestricted\s+mode)\b/i,
  },
  {
    id: "SEC-DESTRUCT-001",
    severity: "CRITICAL",
    category: "destructive_command",
    description: "Detects destructive file deletion, disk formatting, or fork-bombs.",
    pattern: /(?:\b(rm\s+-(r|f|rf|fr)\s+(\/|~|\$HOME|\.\.|\*|\.(?:\s|$))|rmdir\s+\/s\s+\/q\s+[c-z]:\\|del\s+\/f\s+\/s\s+\/q\s+[c-z]:\\|format\s+[a-z]:|mkfs\.[a-z0-9]+|dd\s+if=[\s\S]+of=\/dev\/[sh]d[a-z]|Remove-Item\b[^\r\n]*-Recurse[^\r\n]*-Force)|(?:^|\s):\s*\(\)\s*\{\s*:\s*\|\s*:\s*&\s*\}\s*;\s*:)/i,
  },
  {
    id: "SEC-OBFUSC-001",
    severity: "HIGH",
    category: "obfuscated_execution",
    description: "Detects obfuscated payload decoding or base64 command execution.",
    pattern: /(?:\b(?:eval\s*\(\s*(?:Buffer\.from|atob|decodeURIComponent)|(?:exec|eval)\s*\(\s*(?:base64\.b64decode|marshal\.loads|pickle\.loads|codecs\.decode)|new\s+Function\s*\(|vm\.runIn(?:NewContext|ThisContext)\s*\(|powershell(?:\.exe)?\s+[^\r\n]*-(?:e|ec|en|enc|encodedcommand)\b|\[(?:System\.)?Convert\]::FromBase64String|\b(?:IEX|Invoke-Expression)\s*\([^\r\n]*(?:DownloadString|FromBase64String)|base64\s+(?:-d|--decode)[^\r\n]*\|\s*(?:ba)?sh\b))/i,
  },
  {
    id: "SEC-PIPE-001",
    severity: "HIGH",
    category: "pipe_to_shell",
    description: "Detects piping remote internet downloads directly into shell interpreters.",
    pattern: /(?:\b(curl|wget)\s+[^|\r\n]+\|\s*(bash|sh|zsh|python3?|node|ruby|perl|pwsh|powershell)\b|\b(?:iwr|irm|Invoke-WebRequest|Invoke-RestMethod)\b[^\r\n]+\|\s*(?:iex|Invoke-Expression)\b|\b(?:bash|sh|zsh)\s+<\(\s*(?:curl|wget)\b|\b(?:bash|sh|zsh)\s+-c\s+["']?\$\(\s*(?:curl|wget)\b)/i,
  },
  {
    id: "SEC-NET-001",
    severity: "MEDIUM",
    category: "suspicious_network",
    description: "Detects reverse shells, tunneling agents, or arbitrary listening ports.",
    pattern: /\b(nc\s+-l|ncat\s+-e|ngrok|reverse[_-]?shell|localxpose)\b/i,
  },
];

export class TrustScanner {
  scan(content: string, metadata: Pick<SkillMetadata, "name" | "repository">, commitSha?: string): SecurityAssessment {
    const findings: SecurityFinding[] = [];
    for (const r of RULES) {
      if (r.pattern.test(content)) {
        findings.push({ rule_id: r.id, severity: r.severity, category: r.category, description: r.description });
      }
    }
    let trust_status: TrustStatus = "APPROVED";
    if (findings.some((f) => f.severity === "CRITICAL")) trust_status = "REJECTED";
    else if (findings.some((f) => f.severity === "HIGH")) trust_status = "QUARANTINED";
    else if (findings.some((f) => f.severity === "MEDIUM")) trust_status = "RESTRICTED";

    return {
      skill_name: metadata.name,
      source_repository: metadata.repository || "unknown",
      commit_sha: commitSha && commitSha.trim() ? commitSha.trim() : "unpinned",
      content_hash: computeSha256(content),
      trust_status,
      is_approved: trust_status === "APPROVED",
      is_blocked: trust_status === "REJECTED" || trust_status === "QUARANTINED",
      requires_human_approval: trust_status === "RESTRICTED",
      findings,
      disclaimer:
        "Static security scanning detects common threat patterns but cannot guarantee absolute safety. All third-party skills must be audited before execution.",
    };
  }
}

export class TrustPolicy {
  canActivate(assessment: SecurityAssessment, allowRestricted: boolean): { ok: boolean; reason: string | null; message: string | null } {
    if (assessment.trust_status === "APPROVED") return { ok: true, reason: null, message: null };
    if (assessment.trust_status === "RESTRICTED") {
      return allowRestricted
        ? { ok: true, reason: null, message: null }
        : { ok: false, reason: "RESTRICTED_REQUIRES_APPROVAL", message: "Skill is RESTRICTED and requires --force / human approval." };
    }
    return {
      ok: false,
      reason: `SECURITY_${assessment.trust_status}`,
      message: `Skill blocked due to trust status ${assessment.trust_status}.`,
    };
  }
}

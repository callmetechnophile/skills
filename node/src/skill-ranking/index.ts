import { SkillMetadata } from '../skill-registry/index.js';

export type ConfidenceBand = 'high' | 'medium' | 'low' | 'insufficient';

export interface RankedSkill {
  id: string;
  name: string;
  description: string;
  score: number;
  confidence: number;
  lexical_score: number;
  semantic_score: number;
  matched_tokens: string[];
  trust_status?: string;
}

export interface SearchResult {
  query: string;
  candidates_evaluated: number;
  mode_used: string;
  fallback_used: boolean;
  fallback_reason: string | null;
  abstained: boolean;
  confidence_band: ConfidenceBand;
  top_confidence: number;
  abstention_reason: string | null;
  results: RankedSkill[];
}

export interface EmbeddingProvider {
  readonly name: string;
  readonly isNeural: boolean;
  embed(text: string): number[];
}

export const ABSTENTION_THRESHOLD = 0.42;

const STOP_WORDS = new Set([
  'a', 'an', 'the', 'and', 'or', 'but', 'in', 'on', 'at', 'to', 'for', 'of',
  'with', 'by', 'from', 'is', 'are', 'was', 'were', 'be', 'been', 'being',
  'do', 'does', 'did', 'it', 'this', 'that', 'these', 'those', 'as', 'into',
]);

export function tokenize(text: string): string[] {
  return text
    .toLowerCase()
    .replace(/[^a-z0-9_+-]+/g, ' ')
    .split(/\s+/)
    .filter((t) => t.length > 1 && !STOP_WORDS.has(t));
}

export class TrigramHashEmbeddingProvider implements EmbeddingProvider {
  public readonly name = 'trigram-hash-v1';
  public readonly isNeural = false;
  private readonly dims: number;

  constructor(dims = 128) {
    this.dims = dims;
  }

  public embed(text: string): number[] {
    const vec = new Array<number>(this.dims).fill(0);
    const normText = text.toLowerCase().trim();
    if (!normText) return vec;

    const padded = `  ${normText}  `;
    for (let i = 0; i <= padded.length - 3; i++) {
      const gram = padded.slice(i, i + 3);
      let h = 2166136261;
      for (let j = 0; j < gram.length; j++) {
        h ^= gram.charCodeAt(j);
        h = Math.imul(h, 16777619);
      }
      const idx = (h >>> 0) % this.dims;
      vec[idx] += 1;
    }

    let mag = 0;
    for (let i = 0; i < vec.length; i++) mag += vec[i] * vec[i];
    mag = Math.sqrt(mag);
    if (mag > 0) {
      for (let i = 0; i < vec.length; i++) vec[i] /= mag;
    }
    return vec;
  }
}

export function cosineSimilarity(a: number[], b: number[]): number {
  const len = Math.min(a.length, b.length);
  let dot = 0;
  for (let i = 0; i < len; i++) dot += a[i] * b[i];
  return Math.max(0, Math.min(1, dot));
}

export class LexicalMatcher {
  public score(query: string, skill: SkillMetadata): { score: number; matched: string[] } {
    const qTokens = Array.from(new Set(tokenize(query)));
    if (qTokens.length === 0) return { score: 0, matched: [] };

    const idTokens = new Set(tokenize(skill.id));
    const nameTokens = new Set(tokenize(skill.name));
    const descTokens = new Set(tokenize(skill.description));
    const tagTokens = new Set(tokenize(skill.tags.join(' ')));
    const bodyTokens = new Set<string>();

    let weightedHits = 0;
    const matched: string[] = [];

    for (const tok of qTokens) {
      let tokScore = 0;
      const stem = tok.length >= 5 ? tok.slice(0, 5) : tok;
      const hasStem = (set: Set<string>) =>
        set.has(tok) || (stem.length >= 4 && Array.from(set).some((s) => s.startsWith(stem) || tok.startsWith(s.slice(0, 5))));

      if (idTokens.has(tok) || nameTokens.has(tok)) {
        tokScore = 1.0;
      } else if (tagTokens.has(tok)) {
        tokScore = 0.85;
      } else if (descTokens.has(tok)) {
        tokScore = 0.75;
      } else if (hasStem(idTokens) || hasStem(nameTokens) || hasStem(tagTokens) || hasStem(descTokens)) {
        tokScore = 0.7;
      } else if (hasStem(bodyTokens)) {
        tokScore = 0.45;
      }
      if (tokScore > 0) {
        weightedHits += tokScore;
        matched.push(tok);
      }
    }

    const phrase = query.toLowerCase().trim();
    const haystack = `${skill.id} ${skill.name} ${skill.description}`.toLowerCase();
    const phraseBoost = phrase.length >= 4 && haystack.includes(phrase) ? 0.15 : 0;

    const raw = weightedHits / qTokens.length + phraseBoost;
    return { score: Math.min(1, raw), matched };
  }
}

export class EmbeddingMatcher {
  private readonly provider: EmbeddingProvider;

  constructor(provider?: EmbeddingProvider) {
    this.provider = provider ?? new TrigramHashEmbeddingProvider();
  }

  public get isNeural(): boolean {
    return this.provider.isNeural;
  }

  public score(query: string, skill: SkillMetadata): number {
    const qVec = this.provider.embed(query);
    const docText = `${skill.name} ${skill.description} ${skill.tags.join(' ')}`;
    const dVec = this.provider.embed(docText);
    return cosineSimilarity(qVec, dVec);
  }
}

export function classifyConfidenceBand(confidence: number): ConfidenceBand {
  if (confidence >= 0.75) return 'high';
  if (confidence >= 0.55) return 'medium';
  if (confidence >= ABSTENTION_THRESHOLD) return 'low';
  return 'insufficient';
}

export class HybridRanker {
  private readonly lexical = new LexicalMatcher();
  private readonly semantic: EmbeddingMatcher;

  constructor(provider?: EmbeddingProvider) {
    this.semantic = new EmbeddingMatcher(provider);
  }

  public search(
    query: string,
    skills: SkillMetadata[],
    options: { limit?: number; mode?: string; allowAbstain?: boolean } = {},
  ): SearchResult {
    const limit = Math.max(1, options.limit ?? 5);
    const allowAbstain = options.allowAbstain ?? true;
    const dedup = new Map<string, SkillMetadata>();
    for (const s of skills) {
      if (!dedup.has(s.id)) dedup.set(s.id, s);
    }
    const candidates = Array.from(dedup.values());

    const scored: RankedSkill[] = candidates.map((skill) => {
      const lex = this.lexical.score(query, skill);
      const sem = this.semantic.score(query, skill);
      // Lexical-dominant calibration when no neural model is loaded
      const combined = lex.score > 0
        ? Math.min(1, lex.score * 0.78 + sem * 0.22)
        : Math.min(0.35, sem * 0.45);
      const confidence = Math.round(combined * 10000) / 10000;
      return {
        id: skill.id,
        name: skill.name,
        description: skill.description,
        score: confidence,
        confidence,
        lexical_score: Math.round(lex.score * 10000) / 10000,
        semantic_score: Math.round(sem * 10000) / 10000,
        matched_tokens: lex.matched,
      };
    });

    scored.sort((a, b) => {
      if (b.score !== a.score) return b.score - a.score;
      return a.id.localeCompare(b.id);
    });

    const topConfidence = scored.length > 0 ? scored[0].confidence : 0;
    const band = classifyConfidenceBand(topConfidence);
    const abstained = allowAbstain && (scored.length === 0 || topConfidence < ABSTENTION_THRESHOLD);

    return {
      query,
      candidates_evaluated: candidates.length,
      mode_used: this.semantic.isNeural ? (options.mode ?? 'hybrid') : 'lexical-trigram-fallback',
      fallback_used: !this.semantic.isNeural,
      fallback_reason: this.semantic.isNeural
        ? null
        : 'Node.js distribution uses deterministic lexical+trigram fallback; ONNX neural embeddings are unsupported in Node.js',
      abstained,
      confidence_band: band,
      top_confidence: topConfidence,
      abstention_reason: abstained
        ? `Top confidence ${topConfidence.toFixed(4)} is below abstention threshold ${ABSTENTION_THRESHOLD}`
        : null,
      results: abstained ? [] : scored.slice(0, limit),
    };
  }
}

import type {
  AnalysisConfidence,
  AnswerEvidence,
  ComponentExplanation,
  ComponentRisk,
  EngineeringRecommendation,
  EvidenceReference,
  ImpactAnswer,
  ImpactPath,
  ImpactedResource,
  RecommendationCategory,
  ResourceIdentity,
  RiskLevel,
} from "../types";
import { parseProviderID, resourceKey, sameResourceIdentity } from "../utils/resource";

export interface AffectedComponentViewModel {
  key: string;
  resource: ResourceIdentity;
  name: string;
  namespace: string;
  cluster: string;
  depth: number;
  isDirect: boolean;
  impactType: string;
  shortReason: string;
  riskLevel: RiskLevel;
  riskScore: number | null;
  riskFactors: ComponentRisk["factors"];
  confidenceLevel: string;
  confidenceScore: number | null;
  explanation: ComponentExplanation | null;
  paths: ImpactPath[];
  evidenceRefs: EvidenceReference[];
  evidenceDetails: AnswerEvidence[];
  unresolvedEvidenceCount: number;
  linkedRecommendations: EngineeringRecommendation[];
}

export interface RiskDistribution {
  CRITICAL: number;
  HIGH: number;
  MEDIUM: number;
  LOW: number;
  UNKNOWN: number;
}

export type ComponentSortBy = "risk_desc" | "hops_asc" | "name_asc";
export type ComponentScopeFilter = "all" | "direct" | "indirect";

export interface ComponentFilterState {
  search: string;
  scope: ComponentScopeFilter;
  risk: "all" | "CRITICAL" | "HIGH" | "MEDIUM" | "LOW";
  sortBy: ComponentSortBy;
}

const RISK_RANK: Record<string, number> = {
  CRITICAL: 4,
  HIGH: 3,
  MEDIUM: 2,
  LOW: 1,
};

export function riskRank(level: string | undefined): number {
  if (!level) return 0;
  return RISK_RANK[level.toUpperCase()] ?? 0;
}

/**
 * Join ImpactAnswer + AnalysisIntelligence into a unified per-component model
 * without fabricating any missing scores, evidence, or explanations.
 */
export function buildAffectedComponentModels(
  answer: ImpactAnswer
): AffectedComponentViewModel[] {
  const intel = answer.intelligence;
  const riskByKey = new Map<string, ComponentRisk>();
  for (const cr of intel?.risk?.components ?? []) {
    riskByKey.set(resourceKey(cr.resource), cr);
  }

  const explByKey = new Map<string, ComponentExplanation>();
  for (const ce of intel?.explanation?.components ?? []) {
    explByKey.set(resourceKey(ce.resource), ce);
  }

  const evidenceById = new Map<string, AnswerEvidence>();
  for (const ev of answer.evidence ?? []) {
    evidenceById.set(ev.id, ev);
  }

  const supportEvById = new Map<string, EvidenceReference>();
  for (const ref of intel?.explanation?.supporting_evidence ?? []) {
    supportEvById.set(ref.id, ref);
  }

  const confidence: AnalysisConfidence | null | undefined = intel?.confidence;

  return answer.impacted_resources.map((ir: ImpactedResource) => {
    const key = resourceKey(ir.resource);
    const parsed = parseProviderID(ir.resource.provider_id);
    const risk = riskByKey.get(key);
    const expl = explByKey.get(key) ?? null;

    // Matching raw paths ending at this resource
    const matchingPaths = (answer.paths ?? []).filter((p) => {
      const last = p.resources[p.resources.length - 1];
      return last ? sameResourceIdentity(last, ir.resource) : false;
    });

    // Gather evidence references from explanation, or fallback to relationships along matching paths
    const evRefsMap = new Map<string, EvidenceReference>();
    if (expl && expl.evidence_references.length > 0) {
      for (const ref of expl.evidence_references) {
        evRefsMap.set(ref.id, ref);
      }
    } else {
      const pathRelKeys = new Set<string>();
      for (const p of matchingPaths) {
        for (const r of p.relationships) {
          pathRelKeys.add(`${resourceKey(r.source)}->${resourceKey(r.target)}:${r.kind}`);
        }
      }
      for (const rel of answer.relationships ?? []) {
        const rk = `${resourceKey(rel.relationship.source)}->${resourceKey(rel.relationship.target)}:${rel.relationship.kind}`;
        if (pathRelKeys.has(rk)) {
          for (const eid of rel.evidence_ids ?? []) {
            if (!evRefsMap.has(eid)) {
              const sup = supportEvById.get(eid);
              const raw = evidenceById.get(eid);
              evRefsMap.set(eid, {
                id: eid,
                resolved: Boolean(sup?.resolved ?? raw),
                provider: sup?.provider ?? raw?.source.provider ?? null,
                collector: sup?.collector ?? raw?.source.collector ?? null,
                observation_type: sup?.observation_type ?? raw?.observation_type ?? null,
                observed_at: sup?.observed_at ?? raw?.observed_at ?? null,
              });
            }
          }
        }
      }
    }

    const evidenceRefs = Array.from(evRefsMap.values());
    const evidenceDetails = evidenceRefs
      .map((r) => evidenceById.get(r.id))
      .filter((x): x is AnswerEvidence => Boolean(x));
    const unresolvedEvidenceCount = evidenceRefs.filter((r) => !r.resolved).length;

    const linkedRecommendations = (intel?.recommendations?.recommendations ?? []).filter(
      (rec) => rec.affected_components.some((c) => sameResourceIdentity(c, ir.resource))
    );

    const shortReason =
      expl?.summary ||
      ir.impact_reason ||
      (ir.impact_type ? ir.impact_type.replace(/_/g, " ") : `Depth ${ir.depth} dependency`);

    return {
      key,
      resource: ir.resource,
      name: parsed.name,
      namespace: parsed.namespace,
      cluster: parsed.cluster,
      depth: ir.depth,
      isDirect: ir.depth === 1,
      impactType: ir.impact_type || (ir.depth === 1 ? "DIRECT" : "TRANSITIVE"),
      shortReason,
      riskLevel: risk?.level ?? "UNSPECIFIED",
      riskScore: risk?.score ?? null,
      riskFactors: risk?.factors ?? [],
      confidenceLevel: confidence?.level ?? "UNSPECIFIED",
      confidenceScore: confidence?.score ?? null,
      explanation: expl,
      paths: matchingPaths,
      evidenceRefs,
      evidenceDetails,
      unresolvedEvidenceCount,
      linkedRecommendations,
    };
  });
}

export function computeRiskDistribution(
  items: AffectedComponentViewModel[]
): RiskDistribution {
  const dist: RiskDistribution = {
    CRITICAL: 0,
    HIGH: 0,
    MEDIUM: 0,
    LOW: 0,
    UNKNOWN: 0,
  };
  for (const item of items) {
    const lvl = item.riskLevel.toUpperCase();
    if (lvl === "CRITICAL" || lvl === "HIGH" || lvl === "MEDIUM" || lvl === "LOW") {
      dist[lvl] += 1;
    } else {
      dist.UNKNOWN += 1;
    }
  }
  return dist;
}

export function filterAndSortComponents(
  items: AffectedComponentViewModel[],
  filters: ComponentFilterState
): AffectedComponentViewModel[] {
  const q = filters.search.trim().toLowerCase();
  const filtered = items.filter((item) => {
    if (filters.scope === "direct" && !item.isDirect) return false;
    if (filters.scope === "indirect" && item.isDirect) return false;
    if (filters.risk !== "all" && item.riskLevel.toUpperCase() !== filters.risk) return false;
    if (q) {
      const hay = `${item.name} ${item.resource.resource_type} ${item.namespace} ${item.cluster} ${item.resource.provider_id} ${item.shortReason}`.toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });

  const sorted = [...filtered];
  sorted.sort((a, b) => {
    if (filters.sortBy === "risk_desc") {
      const rankDiff = riskRank(b.riskLevel) - riskRank(a.riskLevel);
      if (rankDiff !== 0) return rankDiff;
      const scoreDiff = (b.riskScore ?? -1) - (a.riskScore ?? -1);
      if (scoreDiff !== 0) return scoreDiff;
      if (a.depth !== b.depth) return a.depth - b.depth;
      return a.name.localeCompare(b.name);
    }
    if (filters.sortBy === "hops_asc") {
      if (a.depth !== b.depth) return a.depth - b.depth;
      const rankDiff = riskRank(b.riskLevel) - riskRank(a.riskLevel);
      if (rankDiff !== 0) return rankDiff;
      return a.name.localeCompare(b.name);
    }
    return a.name.localeCompare(b.name);
  });
  return sorted;
}

export interface RecommendationGroup {
  key: string;
  label: string;
  recommendations: EngineeringRecommendation[];
}

const CATEGORY_ORDER: Array<{ match: RecommendationCategory[]; key: string; label: string }> = [
  { match: ["VALIDATION"], key: "validate", label: "Validate" },
  { match: ["TESTING"], key: "test", label: "Test" },
  { match: ["MONITORING"], key: "monitor", label: "Monitor" },
  { match: ["ISOLATION"], key: "isolate", label: "Isolate" },
  { match: ["ROLLBACK"], key: "rollback", label: "Rollback preparation" },
  {
    match: ["DEPENDENCY_REVIEW", "INVESTIGATION"],
    key: "investigate",
    label: "Investigate unknown dependencies",
  },
];

export function mapRecommendationCategoryLabel(cat: RecommendationCategory): {
  key: string;
  label: string;
} {
  const upper = (cat || "").toUpperCase();
  for (const entry of CATEGORY_ORDER) {
    if (entry.match.includes(upper)) {
      return { key: entry.key, label: entry.label };
    }
  }
  return { key: "other", label: cat || "Other checks" };
}

export function groupRecommendationsByCategory(
  recommendations: EngineeringRecommendation[]
): RecommendationGroup[] {
  const buckets = new Map<string, RecommendationGroup>();
  for (const entry of CATEGORY_ORDER) {
    buckets.set(entry.key, { key: entry.key, label: entry.label, recommendations: [] });
  }

  for (const rec of recommendations) {
    const mapped = mapRecommendationCategoryLabel(rec.category);
    let group = buckets.get(mapped.key);
    if (!group) {
      group = { key: mapped.key, label: mapped.label, recommendations: [] };
      buckets.set(mapped.key, group);
    }
    group.recommendations.push(rec);
  }

  return Array.from(buckets.values()).filter((g) => g.recommendations.length > 0);
}

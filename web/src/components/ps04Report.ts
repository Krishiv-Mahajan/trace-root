import type {
  Ps04AnalyzeResponse,
  Ps04AnalyzeSummary,
  Ps04Component,
  Ps04CriticalPath,
} from "../types";
import {
  summarizePs04BlastRadiusByDomain,
  type Ps04DomainRiskRow,
} from "./ps04Summary.ts";

export interface Ps04ReportPathRow {
  component_id: string;
  component_name: string;
  domain: string;
  risk: string;
  hops: number;
  path: string[];
}

export interface Ps04ReportRecommendationRow {
  component_id: string;
  component_name: string;
  risk: string;
  hops: number;
  recommendation: string;
}

export interface Ps04ReportEvidenceCounts {
  unique_edges: number;
  confirmed: number;
  observed: number;
  inferred: number;
  missing: number;
  with_telemetry: number;
}

export interface Ps04ImpactReportData {
  change_id: string;
  change_type: string;
  urgency: string;
  description: string;
  root_component: Ps04Component | null;
  summary: Ps04AnalyzeSummary;
  affected_domains: Ps04DomainRiskRow[];
  critical_path: Ps04CriticalPath | null;
  representative_paths: Ps04ReportPathRow[];
  omitted_paths_count: number;
  recommendations: Ps04ReportRecommendationRow[];
  omitted_recommendations_count: number;
  evidence_counts: Ps04ReportEvidenceCounts;
  limitations: string[];
}

const RISK_PRIORITY: Record<string, number> = {
  High: 3,
  Degraded: 2,
  Uncertain: 1,
};

const MAX_REPORT_PATHS = 8;
const MAX_REPORT_RECOMMENDATIONS = 10;

/**
 * Build a compact, one-page impact report strictly from an existing `Ps04AnalyzeResponse`.
 * Performs no impact recalculation and fabricates no data.
 */
export function buildPs04ImpactReport(
  analysis: Ps04AnalyzeResponse,
  knownDomains: string[] = []
): Ps04ImpactReportData {
  const domainSummary = summarizePs04BlastRadiusByDomain(
    analysis.exposures,
    knownDomains
  );
  const affected_domains = domainSummary.rows.filter((r) => r.total > 0);

  const dependents = analysis.exposures
    .filter((e) => e.hops > 0)
    .slice()
    .sort((a, b) => {
      const rDiff = (RISK_PRIORITY[b.risk] ?? 0) - (RISK_PRIORITY[a.risk] ?? 0);
      if (rDiff !== 0) return rDiff;
      if (a.hops !== b.hops) return a.hops - b.hops;
      return a.component_id.localeCompare(b.component_id);
    });

  const representative_paths: Ps04ReportPathRow[] = (() => {
    const selected: typeof dependents = [];
    const selectedIds = new Set<string>();

    // Ensure representation from each risk category present (High, Degraded, Uncertain)
    for (const tier of ["High", "Degraded", "Uncertain"]) {
      const firstInTier = dependents.find((e) => e.risk === tier);
      if (firstInTier && selected.length < MAX_REPORT_PATHS) {
        selected.push(firstInTier);
        selectedIds.add(firstInTier.component_id);
      }
    }

    // Fill remaining slots in deterministic priority order (risk desc, hops asc, component_id asc)
    for (const e of dependents) {
      if (selected.length >= MAX_REPORT_PATHS) break;
      if (!selectedIds.has(e.component_id)) {
        selected.push(e);
        selectedIds.add(e.component_id);
      }
    }

    selected.sort((a, b) => {
      const rDiff = (RISK_PRIORITY[b.risk] ?? 0) - (RISK_PRIORITY[a.risk] ?? 0);
      if (rDiff !== 0) return rDiff;
      if (a.hops !== b.hops) return a.hops - b.hops;
      return a.component_id.localeCompare(b.component_id);
    });

    return selected.map((e) => ({
      component_id: e.component_id,
      component_name: e.component_name,
      domain: e.domain || "Unspecified",
      risk: e.risk,
      hops: e.hops,
      path: e.path,
    }));
  })();

  const rootExp = analysis.exposures.find((e) => e.hops === 0);
  const allRecs: Ps04ReportRecommendationRow[] = [
    ...(rootExp && rootExp.recommendation
      ? [
          {
            component_id: rootExp.component_id,
            component_name: rootExp.component_name,
            risk: rootExp.risk,
            hops: 0,
            recommendation: rootExp.recommendation,
          },
        ]
      : []),
    ...dependents
      .filter((e) => Boolean(e.recommendation?.trim()))
      .map((e) => ({
        component_id: e.component_id,
        component_name: e.component_name,
        risk: e.risk,
        hops: e.hops,
        recommendation: e.recommendation,
      })),
  ];

  const recommendations = allRecs.slice(0, MAX_REPORT_RECOMMENDATIONS);

  const seenEdges = new Set<string>();
  const evidence_counts: Ps04ReportEvidenceCounts = {
    unique_edges: 0,
    confirmed: 0,
    observed: 0,
    inferred: 0,
    missing: 0,
    with_telemetry: 0,
  };

  for (const exp of analysis.exposures) {
    for (const pe of exp.path_edges) {
      const eid = pe.dependency.edge_id;
      if (seenEdges.has(eid)) continue;
      seenEdges.add(eid);
      evidence_counts.unique_edges += 1;
      const ev = (pe.dependency.evidence || "").trim();
      if (ev === "Confirmed") evidence_counts.confirmed += 1;
      else if (ev === "Observed") evidence_counts.observed += 1;
      else if (ev === "Inferred") evidence_counts.inferred += 1;
      else evidence_counts.missing += 1;
      if (pe.telemetry && pe.telemetry.observation_count > 0) {
        evidence_counts.with_telemetry += 1;
      }
    }
  }

  return {
    change_id: analysis.change?.change_id || "AD-HOC",
    change_type: analysis.change?.change_type || "Simulated Change",
    urgency: analysis.change?.urgency || "—",
    description: analysis.change?.description || "",
    root_component: analysis.root_component ?? null,
    summary: analysis.summary ?? {
      total_exposed: dependents.length,
      direct_count: dependents.filter((e) => e.hops === 1).length,
      indirect_count: dependents.filter((e) => e.hops >= 2).length,
      max_hops: dependents.reduce((m, e) => Math.max(m, e.hops), 0),
      high_risk_count: domainSummary.totals.high,
      degraded_risk_count: domainSummary.totals.degraded,
      uncertain_risk_count: domainSummary.totals.uncertain,
    },
    affected_domains,
    critical_path: analysis.critical_path ?? null,
    representative_paths,
    omitted_paths_count: Math.max(0, dependents.length - representative_paths.length),
    recommendations,
    omitted_recommendations_count: Math.max(0, allRecs.length - recommendations.length),
    evidence_counts,
    limitations: analysis.limitations,
  };
}

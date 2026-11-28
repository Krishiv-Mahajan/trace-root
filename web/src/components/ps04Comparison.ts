import type {
  Ps04AnalyzeResponse,
  Ps04AnalyzeSummary,
  Ps04Component,
  Ps04CriticalPath,
} from "../types";
import {
  comparePs04Domains,
  summarizePs04BlastRadiusByDomain,
  type Ps04DomainRiskRow,
} from "./ps04Summary.ts";

export interface Ps04ComparisonRecommendation {
  component_id: string;
  component_name: string;
  risk: string;
  hops: number;
  recommendation: string;
}

export interface Ps04ChangeSideSummary {
  change_id: string;
  change_type: string;
  urgency: string;
  description: string;
  root_component: Ps04Component | null;
  summary: Ps04AnalyzeSummary;
  affected_domains: Ps04DomainRiskRow[];
  critical_path: Ps04CriticalPath | null;
  recommendations: Ps04ComparisonRecommendation[];
}

export type Ps04ComparisonWinner = "A" | "B" | "tie";

export interface Ps04ComparisonInsights {
  more_exposed: Ps04ComparisonWinner;
  exposed_delta: number;
  exposed_text: string;
  higher_risk: Ps04ComparisonWinner;
  high_risk_delta: number;
  high_risk_text: string;
  deeper_propagation: Ps04ComparisonWinner;
  max_hops_delta: number;
  depth_text: string;
  shared_domains: string[];
  only_a_domains: string[];
  only_b_domains: string[];
  both_zero_impact: boolean;
}

export interface Ps04ComparisonResult {
  a: Ps04ChangeSideSummary;
  b: Ps04ChangeSideSummary;
  insights: Ps04ComparisonInsights;
}

const RISK_PRIORITY: Record<string, number> = {
  High: 3,
  Degraded: 2,
  Uncertain: 1,
};

export function canCompareChanges(changeIdA: string, changeIdB: string): boolean {
  const a = changeIdA.trim();
  const b = changeIdB.trim();
  return Boolean(a && b && a !== b);
}

function summarizeSide(
  analysis: Ps04AnalyzeResponse,
  knownDomains: string[]
): Ps04ChangeSideSummary {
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

  const rootExp = analysis.exposures.find((e) => e.hops === 0);
  const recommendations: Ps04ComparisonRecommendation[] = [
    ...(rootExp && rootExp.recommendation?.trim()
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

  const summary: Ps04AnalyzeSummary = analysis.summary ?? {
    total_exposed: dependents.length,
    direct_count: dependents.filter((e) => e.hops === 1).length,
    indirect_count: dependents.filter((e) => e.hops >= 2).length,
    max_hops: dependents.reduce((m, e) => Math.max(m, e.hops), 0),
    high_risk_count: domainSummary.totals.high,
    degraded_risk_count: domainSummary.totals.degraded,
    uncertain_risk_count: domainSummary.totals.uncertain,
  };

  return {
    change_id: analysis.change?.change_id || "AD-HOC",
    change_type: analysis.change?.change_type || "Simulated Change",
    urgency: analysis.change?.urgency || "—",
    description: analysis.change?.description || "",
    root_component: analysis.root_component ?? null,
    summary,
    affected_domains,
    critical_path: analysis.critical_path ?? null,
    recommendations,
  };
}

function compareMetric(
  aVal: number,
  bVal: number
): { winner: Ps04ComparisonWinner; delta: number } {
  if (aVal > bVal) return { winner: "A", delta: aVal - bVal };
  if (bVal > aVal) return { winner: "B", delta: bVal - aVal };
  return { winner: "tie", delta: 0 };
}

/**
 * Build a factual, side-by-side comparison from two existing `Ps04AnalyzeResponse` payloads.
 * Performs no impact recalculation and fabricates no data.
 */
export function buildPs04Comparison(
  analysisA: Ps04AnalyzeResponse,
  analysisB: Ps04AnalyzeResponse,
  knownDomains: string[] = []
): Ps04ComparisonResult {
  const a = summarizeSide(analysisA, knownDomains);
  const b = summarizeSide(analysisB, knownDomains);

  const both_zero_impact =
    a.summary.total_exposed === 0 && b.summary.total_exposed === 0;

  const expCmp = compareMetric(a.summary.total_exposed, b.summary.total_exposed);
  const exposed_text =
    expCmp.winner === "tie"
      ? `Tie: both expose ${a.summary.total_exposed} component${a.summary.total_exposed === 1 ? "" : "s"}`
      : expCmp.winner === "A"
      ? `${a.change_id} exposes more (${a.summary.total_exposed} vs ${b.summary.total_exposed}, +${expCmp.delta})`
      : `${b.change_id} exposes more (${b.summary.total_exposed} vs ${a.summary.total_exposed}, +${expCmp.delta})`;

  const highCmp = compareMetric(
    a.summary.high_risk_count,
    b.summary.high_risk_count
  );
  const high_risk_text =
    highCmp.winner === "tie"
      ? `Tie: both have ${a.summary.high_risk_count} High-risk impact${a.summary.high_risk_count === 1 ? "" : "s"}`
      : highCmp.winner === "A"
      ? `${a.change_id} has more High-risk impacts (${a.summary.high_risk_count} vs ${b.summary.high_risk_count}, +${highCmp.delta})`
      : `${b.change_id} has more High-risk impacts (${b.summary.high_risk_count} vs ${a.summary.high_risk_count}, +${highCmp.delta})`;

  const depthCmp = compareMetric(a.summary.max_hops, b.summary.max_hops);
  const depth_text =
    depthCmp.winner === "tie"
      ? `Tie: both reach ${a.summary.max_hops} hop${a.summary.max_hops === 1 ? "" : "s"}`
      : depthCmp.winner === "A"
      ? `${a.change_id} propagates deeper (${a.summary.max_hops} vs ${b.summary.max_hops} hops, +${depthCmp.delta})`
      : `${b.change_id} propagates deeper (${b.summary.max_hops} vs ${a.summary.max_hops} hops, +${depthCmp.delta})`;

  const domainsA = new Set(a.affected_domains.map((d) => d.domain));
  const domainsB = new Set(b.affected_domains.map((d) => d.domain));

  const shared_domains = Array.from(domainsA)
    .filter((d) => domainsB.has(d))
    .sort(comparePs04Domains);
  const only_a_domains = Array.from(domainsA)
    .filter((d) => !domainsB.has(d))
    .sort(comparePs04Domains);
  const only_b_domains = Array.from(domainsB)
    .filter((d) => !domainsA.has(d))
    .sort(comparePs04Domains);

  return {
    a,
    b,
    insights: {
      more_exposed: expCmp.winner,
      exposed_delta: expCmp.delta,
      exposed_text,
      higher_risk: highCmp.winner,
      high_risk_delta: highCmp.delta,
      high_risk_text,
      deeper_propagation: depthCmp.winner,
      max_hops_delta: depthCmp.delta,
      depth_text,
      shared_domains,
      only_a_domains,
      only_b_domains,
      both_zero_impact,
    },
  };
}

import type { Ps04Exposure } from "../types";

export interface Ps04DomainRiskRow {
  domain: string;
  high: number;
  degraded: number;
  uncertain: number;
  total: number;
}

export interface Ps04BlastRadiusSummary {
  rows: Ps04DomainRiskRow[];
  totals: {
    high: number;
    degraded: number;
    uncertain: number;
    total: number;
  };
}

export function comparePs04Domains(a: string, b: string): number {
  if (a === "Unspecified" && b === "Unspecified") return 0;
  if (a === "Unspecified") return 1;
  if (b === "Unspecified") return -1;
  return a.localeCompare(b);
}

/**
 * Aggregate PS-04 exposed dependents (hops > 0) by domain and risk tier.
 * Matches `Ps04AnalyzeResponse.summary` totals without recalculating risk.
 */
export function summarizePs04BlastRadiusByDomain(
  exposures: Ps04Exposure[],
  knownDomains: string[] = []
): Ps04BlastRadiusSummary {
  const byDomain = new Map<string, Ps04DomainRiskRow>();

  const ensureRow = (domain: string): Ps04DomainRiskRow => {
    let row = byDomain.get(domain);
    if (!row) {
      row = { domain, high: 0, degraded: 0, uncertain: 0, total: 0 };
      byDomain.set(domain, row);
    }
    return row;
  };

  for (const d of knownDomains) {
    const trimmed = d.trim();
    if (trimmed) ensureRow(trimmed);
  }

  const totals = { high: 0, degraded: 0, uncertain: 0, total: 0 };

  for (const exp of exposures) {
    if (exp.hops <= 0) continue; // Root (hops === 0) is excluded from exposed dependents
    const domain = exp.domain?.trim() || "Unspecified";
    const row = ensureRow(domain);
    if (exp.risk === "High") {
      row.high += 1;
      totals.high += 1;
    } else if (exp.risk === "Degraded") {
      row.degraded += 1;
      totals.degraded += 1;
    } else {
      row.uncertain += 1;
      totals.uncertain += 1;
    }
    row.total += 1;
    totals.total += 1;
  }

  const rows = Array.from(byDomain.values()).sort((a, b) =>
    comparePs04Domains(a.domain, b.domain)
  );

  return { rows, totals };
}

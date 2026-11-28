import { describe, it } from "node:test";
import assert from "node:assert/strict";
import type { Ps04AnalyzeResponse } from "../types.ts";
import { buildPs04Comparison, canCompareChanges } from "./ps04Comparison.ts";

function makeResponse(opts: {
  change_id: string;
  component_id: string;
  domain: string;
  exposures: Array<{
    component_id: string;
    domain: string;
    risk: "High" | "Degraded" | "Uncertain";
    hops: number;
    recommendation?: string;
  }>;
  critical_path?: { risk: string; path: string[]; affected_components: string[] } | null;
}): Ps04AnalyzeResponse {
  const dependents = opts.exposures.filter((e) => e.hops > 0);
  return {
    change: {
      change_id: opts.change_id,
      component_id: opts.component_id,
      change_type: "Unavailable",
      description: `Test change ${opts.change_id}`,
      urgency: "Planned",
    },
    root_component: {
      component_id: opts.component_id,
      name: `${opts.component_id}-svc`,
      domain: opts.domain,
      component_type: "Service",
      criticality: "Tier 1",
      version: "v1.0",
      owner: "team-a",
    },
    summary: {
      total_exposed: dependents.length,
      direct_count: dependents.filter((e) => e.hops === 1).length,
      indirect_count: dependents.filter((e) => e.hops >= 2).length,
      max_hops: dependents.reduce((m, e) => Math.max(m, e.hops), 0),
      high_risk_count: dependents.filter((e) => e.risk === "High").length,
      degraded_risk_count: dependents.filter((e) => e.risk === "Degraded").length,
      uncertain_risk_count: dependents.filter((e) => e.risk === "Uncertain").length,
    },
    exposures: opts.exposures.map((e) => ({
      component_id: e.component_id,
      component_name: `${e.component_id}-name`,
      domain: e.domain,
      component_type: "Service",
      risk: e.risk,
      path: e.hops === 0 ? [] : [`E_${e.component_id}`],
      hops: e.hops,
      is_direct: e.hops === 1,
      reason: e.hops === 0 ? "Root" : "R1-R5",
      recommendation: e.recommendation ?? `Test ${e.component_id}`,
      path_edges: [],
    })),
    critical_path: opts.critical_path ?? null,
    rules: [],
    limitations: [],
  };
}

describe("canCompareChanges", () => {
  it("requires two distinct non-empty change IDs", () => {
    assert.equal(canCompareChanges("", "CH002"), false);
    assert.equal(canCompareChanges("CH001", ""), false);
    assert.equal(canCompareChanges("CH001", "CH001"), false);
    assert.equal(canCompareChanges("CH001", "CH002"), true);
  });
});

describe("buildPs04Comparison", () => {
  it("compares two materially different changes with domain overlap and exclusive domains", () => {
    const a = makeResponse({
      change_id: "CH009",
      component_id: "S001",
      domain: "Identity",
      exposures: [
        { component_id: "S001", domain: "Identity", risk: "High", hops: 0 },
        { component_id: "S002", domain: "Identity", risk: "High", hops: 1 },
        { component_id: "S003", domain: "Billing", risk: "Degraded", hops: 2 },
        { component_id: "S004", domain: "Commerce", risk: "Uncertain", hops: 3 },
      ],
      critical_path: { risk: "High", path: ["L001"], affected_components: ["S002"] },
    });

    const b = makeResponse({
      change_id: "CH003",
      component_id: "S010",
      domain: "Analytics",
      exposures: [
        { component_id: "S010", domain: "Analytics", risk: "High", hops: 0 },
        { component_id: "S011", domain: "Billing", risk: "Degraded", hops: 1 },
      ],
      critical_path: { risk: "Degraded", path: ["L010"], affected_components: ["S011"] },
    });

    const cmp = buildPs04Comparison(a, b, ["Analytics", "Billing", "Commerce", "Identity"]);
    assert.equal(cmp.insights.more_exposed, "A");
    assert.equal(cmp.insights.exposed_delta, 2);
    assert.equal(cmp.insights.higher_risk, "A");
    assert.equal(cmp.insights.high_risk_delta, 1);
    assert.equal(cmp.insights.deeper_propagation, "A");
    assert.equal(cmp.insights.max_hops_delta, 2);
    assert.deepEqual(cmp.insights.shared_domains, ["Billing"]);
    assert.deepEqual(cmp.insights.only_a_domains, ["Commerce", "Identity"]);
    assert.deepEqual(cmp.insights.only_b_domains, []);
    assert.equal(cmp.insights.both_zero_impact, false);
  });

  it("handles a zero-impact change paired with an impactful change", () => {
    const zero = makeResponse({
      change_id: "CH002",
      component_id: "S033",
      domain: "Billing",
      exposures: [
        { component_id: "S033", domain: "Billing", risk: "High", hops: 0, recommendation: "Test S033 in isolation." },
      ],
      critical_path: null,
    });

    const impactful = makeResponse({
      change_id: "CH013",
      component_id: "S006",
      domain: "Identity",
      exposures: [
        { component_id: "S006", domain: "Identity", risk: "High", hops: 0 },
        { component_id: "S009", domain: "Billing", risk: "High", hops: 1 },
        { component_id: "S018", domain: "Commerce", risk: "Degraded", hops: 2 },
      ],
      critical_path: { risk: "High", path: ["L013"], affected_components: ["S009"] },
    });

    const cmp = buildPs04Comparison(zero, impactful, ["Billing", "Commerce", "Identity"]);
    assert.equal(cmp.a.summary.total_exposed, 0);
    assert.equal(cmp.a.affected_domains.length, 0);
    assert.equal(cmp.a.critical_path, null);
    assert.equal(cmp.a.recommendations.length, 1);
    assert.equal(cmp.insights.more_exposed, "B");
    assert.equal(cmp.insights.higher_risk, "B");
    assert.equal(cmp.insights.deeper_propagation, "B");
    assert.deepEqual(cmp.insights.shared_domains, []);
    assert.deepEqual(cmp.insights.only_a_domains, []);
    assert.deepEqual(cmp.insights.only_b_domains, ["Billing", "Commerce"]);
    assert.equal(cmp.insights.both_zero_impact, false);
  });

  it("handles ties and both-zero-impact pairs cleanly", () => {
    const z1 = makeResponse({
      change_id: "CH002",
      component_id: "S033",
      domain: "Billing",
      exposures: [{ component_id: "S033", domain: "Billing", risk: "High", hops: 0 }],
    });
    const z2 = makeResponse({
      change_id: "CH005",
      component_id: "S040",
      domain: "Analytics",
      exposures: [{ component_id: "S040", domain: "Analytics", risk: "High", hops: 0 }],
    });

    const cmp = buildPs04Comparison(z1, z2);
    assert.equal(cmp.insights.more_exposed, "tie");
    assert.equal(cmp.insights.higher_risk, "tie");
    assert.equal(cmp.insights.deeper_propagation, "tie");
    assert.equal(cmp.insights.both_zero_impact, true);
    assert.match(cmp.insights.exposed_text, /Tie: both expose 0 components/);
  });
});

import { describe, it } from "node:test";
import assert from "node:assert/strict";
import type { Ps04AnalyzeResponse } from "../types.ts";
import { buildPs04ImpactReport } from "./ps04Report.ts";

describe("buildPs04ImpactReport", () => {
  it("builds a compact report for a multi-hop scenario with deduplicated edge evidence counts", () => {
    const analysis: Ps04AnalyzeResponse = {
      change: {
        change_id: "CH013",
        component_id: "S006",
        change_type: "Unavailable",
        description: "Simulated outage on S006",
        urgency: "Planned",
      },
      root_component: {
        component_id: "S006",
        name: "identity-queue",
        domain: "Identity",
        component_type: "Queue",
        criticality: "Tier 2",
        version: "v1.3",
        owner: "team-id",
      },
      summary: {
        total_exposed: 2,
        direct_count: 1,
        indirect_count: 1,
        max_hops: 2,
        high_risk_count: 1,
        degraded_risk_count: 0,
        uncertain_risk_count: 1,
      },
      exposures: [
        {
          component_id: "S006",
          component_name: "identity-queue",
          domain: "Identity",
          component_type: "Queue",
          risk: "High",
          path: [],
          hops: 0,
          is_direct: false,
          reason: "Root",
          recommendation: "Test S006 in isolation.",
          path_edges: [],
        },
        {
          component_id: "S009",
          component_name: "billing-core",
          domain: "Billing",
          component_type: "Service",
          risk: "High",
          path: ["L013"],
          hops: 1,
          is_direct: true,
          reason: "R1-R5",
          recommendation: "Test S009 on L013.",
          path_edges: [
            {
              dependency: {
                edge_id: "L013",
                consumer_id: "S009",
                provider_id: "S006",
                contract_type: "Data",
                strength: "Hard",
                evidence: "Confirmed",
              },
              telemetry: { edge_id: "L013", observation_count: 5 },
            },
          ],
        },
        {
          component_id: "S018",
          component_name: "commerce-scheduler",
          domain: "Commerce",
          component_type: "Worker",
          risk: "Uncertain",
          path: ["L013", "L030"],
          hops: 2,
          is_direct: false,
          reason: "R1-R5",
          recommendation: "Test S018 on L030.",
          path_edges: [
            {
              dependency: {
                edge_id: "L013",
                consumer_id: "S009",
                provider_id: "S006",
                contract_type: "Data",
                strength: "Hard",
                evidence: "Confirmed",
              },
              telemetry: { edge_id: "L013", observation_count: 5 },
            },
            {
              dependency: {
                edge_id: "L030",
                consumer_id: "S018",
                provider_id: "S009",
                contract_type: "API",
                strength: "Hard",
                evidence: "Inferred",
              },
            },
          ],
        },
      ],
      critical_path: {
        risk: "High",
        path: ["L013"],
        affected_components: ["S009"],
      },
      rules: [],
      limitations: ["R6: simulated exposure."],
    };

    const report = buildPs04ImpactReport(analysis, ["Analytics", "Billing", "Commerce", "Identity"]);
    assert.equal(report.change_id, "CH013");
    assert.equal(report.affected_domains.length, 2);
    assert.deepEqual(
      report.representative_paths.map((p) => p.component_id),
      ["S009", "S018"]
    );
    assert.equal(report.recommendations.length, 3);
    assert.deepEqual(report.evidence_counts, {
      unique_edges: 2,
      confirmed: 1,
      observed: 0,
      inferred: 1,
      missing: 0,
      with_telemetry: 1,
    });
  });

  it("handles zero-impact changes gracefully while preserving root recommendation", () => {
    const analysis: Ps04AnalyzeResponse = {
      change: {
        change_id: "CH002",
        component_id: "S033",
        change_type: "API incompatible",
        description: "No API consumers",
        urgency: "Emergency",
      },
      root_component: {
        component_id: "S033",
        name: "billing-worker",
        domain: "Billing",
        component_type: "Worker",
        criticality: "Tier 0",
        version: "v1.6",
        owner: "team-bill",
      },
      summary: {
        total_exposed: 0,
        direct_count: 0,
        indirect_count: 0,
        max_hops: 0,
        high_risk_count: 0,
        degraded_risk_count: 0,
        uncertain_risk_count: 0,
      },
      exposures: [
        {
          component_id: "S033",
          component_name: "billing-worker",
          domain: "Billing",
          component_type: "Worker",
          risk: "High",
          path: [],
          hops: 0,
          is_direct: false,
          reason: "Root",
          recommendation: "Test S033 in isolation.",
          path_edges: [],
        },
      ],
      rules: [],
      limitations: ["Zero downstream dependents exposed under R1-R2."],
    };

    const report = buildPs04ImpactReport(analysis, ["Billing", "Identity"]);
    assert.equal(report.affected_domains.length, 0);
    assert.equal(report.representative_paths.length, 0);
    assert.equal(report.recommendations.length, 1);
    assert.equal(report.recommendations[0].component_id, "S033");
  });

  it("ensures High, Degraded, and Uncertain representation when > 8 dependents exist", () => {
    const makeDep = (id: string, risk: "High" | "Degraded" | "Uncertain", hops: number) => ({
      component_id: id,
      component_name: id,
      domain: "Platform",
      component_type: "Service",
      risk,
      path: Array.from({ length: hops }, (_, i) => `E${i + 1}`),
      hops,
      is_direct: hops === 1,
      reason: "R1-R5",
      recommendation: `Test ${id}`,
      path_edges: [],
    });

    const analysis: Ps04AnalyzeResponse = {
      change: {
        change_id: "CH_DIVERSE",
        component_id: "S000",
        change_type: "Unavailable",
        description: "Diversity test",
        urgency: "Planned",
      },
      summary: {
        total_exposed: 11,
        direct_count: 5,
        indirect_count: 6,
        max_hops: 3,
        high_risk_count: 2,
        degraded_risk_count: 7,
        uncertain_risk_count: 2,
      },
      exposures: [
        makeDep("H1", "High", 1),
        makeDep("H2", "High", 2),
        makeDep("D1", "Degraded", 1),
        makeDep("D2", "Degraded", 1),
        makeDep("D3", "Degraded", 2),
        makeDep("D4", "Degraded", 2),
        makeDep("D5", "Degraded", 2),
        makeDep("D6", "Degraded", 3),
        makeDep("D7", "Degraded", 3),
        makeDep("U1", "Uncertain", 1),
        makeDep("U2", "Uncertain", 2),
      ],
      rules: [],
      limitations: [],
    };

    const report = buildPs04ImpactReport(analysis);
    assert.equal(report.representative_paths.length, 8);
    assert.equal(report.omitted_paths_count, 3);

    const risks = new Set(report.representative_paths.map((p) => p.risk));
    assert.ok(risks.has("High"));
    assert.ok(risks.has("Degraded"));
    assert.ok(risks.has("Uncertain"));
    assert.deepEqual(
      report.representative_paths.map((p) => p.component_id),
      ["H1", "H2", "D1", "D2", "D3", "D4", "D5", "U1"]
    );
  });
});

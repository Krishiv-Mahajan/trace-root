import { describe, it } from "node:test";
import assert from "node:assert/strict";
import type { Ps04Exposure } from "../types.ts";
import {
  comparePs04Domains,
  summarizePs04BlastRadiusByDomain,
} from "./ps04Summary.ts";

function makeExp(
  component_id: string,
  domain: string,
  risk: "High" | "Degraded" | "Uncertain",
  hops: number
): Ps04Exposure {
  return {
    component_id,
    component_name: component_id,
    domain,
    component_type: "Service",
    risk,
    path: hops === 0 ? [] : ["L1"],
    hops,
    is_direct: hops === 1,
    reason: "R6",
    recommendation: "Test",
    path_edges: [],
  };
}

describe("summarizePs04BlastRadiusByDomain", () => {
  it("groups multi-domain, multi-risk dependents accurately and excludes root (hops=0)", () => {
    // Models CH013-like profile: root + High/Degraded/Uncertain across multiple domains
    const exposures: Ps04Exposure[] = [
      makeExp("S006", "Identity", "High", 0), // root
      makeExp("S009", "Identity", "High", 1),
      makeExp("S001", "Identity", "Degraded", 1),
      makeExp("S007", "Identity", "Degraded", 1),
      makeExp("S008", "Identity", "Uncertain", 1),
      makeExp("S018", "Commerce", "Uncertain", 3),
      makeExp("S042", "Fulfillment", "Degraded", 5),
      makeExp("S052", "Platform", "Uncertain", 3),
    ];

    const res = summarizePs04BlastRadiusByDomain(exposures, [
      "Analytics",
      "Billing",
      "Commerce",
      "Fulfillment",
      "Identity",
      "Platform",
    ]);

    assert.deepEqual(res.totals, { high: 1, degraded: 3, uncertain: 3, total: 7 });
    assert.equal(res.rows.length, 6);

    const idRow = res.rows.find((r) => r.domain === "Identity")!;
    assert.deepEqual(idRow, { domain: "Identity", high: 1, degraded: 2, uncertain: 1, total: 4 });

    const analyticsRow = res.rows.find((r) => r.domain === "Analytics")!;
    assert.deepEqual(analyticsRow, { domain: "Analytics", high: 0, degraded: 0, uncertain: 0, total: 0 });
  });

  it("handles zero-dependent scenarios consistently (CH002-like)", () => {
    const exposures: Ps04Exposure[] = [makeExp("S033", "Billing", "High", 0)];
    const res = summarizePs04BlastRadiusByDomain(exposures, ["Billing", "Identity"]);

    assert.deepEqual(res.totals, { high: 0, degraded: 0, uncertain: 0, total: 0 });
    assert.deepEqual(res.rows, [
      { domain: "Billing", high: 0, degraded: 0, uncertain: 0, total: 0 },
      { domain: "Identity", high: 0, degraded: 0, uncertain: 0, total: 0 },
    ]);
  });

  it("handles missing/blank domain as Unspecified", () => {
    const exposures: Ps04Exposure[] = [
      makeExp("S1", "Core", "High", 0),
      makeExp("S2", "", "Degraded", 1),
    ];
    const res = summarizePs04BlastRadiusByDomain(exposures);
    assert.deepEqual(res.totals, { high: 0, degraded: 1, uncertain: 0, total: 1 });
    assert.deepEqual(res.rows, [
      { domain: "Unspecified", high: 0, degraded: 1, uncertain: 0, total: 1 },
    ]);
  });

  it("sorts Unspecified last, returns 0 when both are Unspecified, and sorts others alphabetically", () => {
    assert.equal(comparePs04Domains("Unspecified", "Unspecified"), 0);
    assert.ok(comparePs04Domains("Unspecified", "Zebra") > 0);
    assert.ok(comparePs04Domains("Zebra", "Unspecified") < 0);
    assert.ok(comparePs04Domains("Analytics", "Billing") < 0);
  });
});

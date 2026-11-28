import { describe, it } from "node:test";
import assert from "node:assert/strict";
import type { ImpactAnswer } from "../types.ts";
import {
  buildAffectedComponentModels,
  computeRiskDistribution,
  filterAndSortComponents,
  groupRecommendationsByCategory,
} from "./investigationHelpers.ts";

function makeSampleAnswer(): ImpactAnswer {
  return {
    target: {
      provider: "kubernetes",
      resource_type: "Service",
      provider_id: "prod/payments/payments-api",
    },
    summary: {
      impacted_count: 3,
      direct_count: 2,
      indirect_count: 1,
      max_depth: 2,
    },
    impacted_resources: [
      {
        resource: {
          provider: "kubernetes",
          resource_type: "Deployment",
          provider_id: "prod/payments/checkout-worker",
        },
        depth: 1,
        impact_type: "DIRECT_DEPENDENCY",
        impact_reason: "Calls payments-api over HTTP",
      },
      {
        resource: {
          provider: "kubernetes",
          resource_type: "Deployment",
          provider_id: "prod/edge/api-gateway",
        },
        depth: 2,
        impact_type: "TRANSITIVE_DEPENDENCY",
        impact_reason: "Routes through checkout-worker",
      },
      {
        resource: {
          provider: "kubernetes",
          resource_type: "CronJob",
          provider_id: "prod/analytics/nightly-sync",
        },
        depth: 1,
        impact_type: "DIRECT_DEPENDENCY",
      },
    ],
    relationships: [
      {
        relationship: {
          source: { provider: "kubernetes", resource_type: "Deployment", provider_id: "prod/payments/checkout-worker" },
          target: { provider: "kubernetes", resource_type: "Service", provider_id: "prod/payments/payments-api" },
          kind: "CALLS",
          category: "NETWORK",
        },
        state: "CONFIRMED",
        evidence_ids: ["ev-1", "ev-missing"],
      },
    ],
    paths: [
      {
        resources: [
          { provider: "kubernetes", resource_type: "Service", provider_id: "prod/payments/payments-api" },
          { provider: "kubernetes", resource_type: "Deployment", provider_id: "prod/payments/checkout-worker" },
        ],
        relationships: [
          {
            source: { provider: "kubernetes", resource_type: "Deployment", provider_id: "prod/payments/checkout-worker" },
            target: { provider: "kubernetes", resource_type: "Service", provider_id: "prod/payments/payments-api" },
            kind: "CALLS",
            category: "NETWORK",
          },
        ],
      },
    ],
    evidence: [
      {
        id: "ev-1",
        source: { provider: "kubernetes", collector: "istio-telemetry" },
        observed_at: "2026-11-28T10:00:00Z",
        observation_type: "TRACE_EDGE",
      },
    ],
    explanation_facts: [],
    intelligence: {
      status: "PARTIAL",
      warnings: [],
      confidence: {
        target: { provider: "kubernetes", resource_type: "Service", provider_id: "prod/payments/payments-api" },
        score: 72,
        level: "MEDIUM",
        summary: "Partial telemetry coverage",
        factors: [],
      },
      risk: {
        target: { provider: "kubernetes", resource_type: "Service", provider_id: "prod/payments/payments-api" },
        score: 80,
        level: "HIGH",
        summary_factors: [],
        components: [
          {
            resource: { provider: "kubernetes", resource_type: "Deployment", provider_id: "prod/payments/checkout-worker" },
            depth: 1,
            impact_type: "DIRECT_DEPENDENCY",
            score: 85,
            level: "CRITICAL",
            factors: [{ rule_id: "R-DIRECT", points: 40, description: "Direct runtime dependency" }],
          },
          {
            resource: { provider: "kubernetes", resource_type: "Deployment", provider_id: "prod/edge/api-gateway" },
            depth: 2,
            impact_type: "TRANSITIVE_DEPENDENCY",
            score: 60,
            level: "HIGH",
            factors: [],
          },
          {
            resource: { provider: "kubernetes", resource_type: "CronJob", provider_id: "prod/analytics/nightly-sync" },
            depth: 1,
            impact_type: "DIRECT_DEPENDENCY",
            score: 25,
            level: "LOW",
            factors: [],
          },
        ],
      },
      explanation: {
        target: { provider: "kubernetes", resource_type: "Service", provider_id: "prod/payments/payments-api" },
        overall_summary: "3 components affected",
        components: [
          {
            resource: { provider: "kubernetes", resource_type: "Deployment", provider_id: "prod/payments/checkout-worker" },
            impact_type: "DIRECT_DEPENDENCY",
            depth: 1,
            summary: "Directly calls payments-api for checkout authorization",
            reasons: [{ rule_id: "E1", category: "EXPOSURE", text: "Direct consumer" }],
            paths: [],
            relationships: [],
            evidence_references: [
              { id: "ev-1", resolved: true, provider: "kubernetes", collector: "istio-telemetry", observation_type: "TRACE_EDGE", observed_at: "2026-11-28T10:00:00Z" },
              { id: "ev-missing", resolved: false },
            ],
          },
        ],
        propagations: [],
        supporting_evidence: [],
        uncertainties_and_limitations: [],
      },
      recommendations: {
        target: { provider: "kubernetes", resource_type: "Service", provider_id: "prod/payments/payments-api" },
        summary: "Run pre-change checks",
        recommendations: [
          {
            rule_id: "REC-VAL",
            category: "VALIDATION",
            priority: "HIGH",
            title: "Validate checkout contract",
            action: "Verify API compatibility",
            triggers: [],
            affected_components: [
              { provider: "kubernetes", resource_type: "Deployment", provider_id: "prod/payments/checkout-worker" },
            ],
          },
          {
            rule_id: "REC-INV",
            category: "DEPENDENCY_REVIEW",
            priority: "MEDIUM",
            title: "Investigate unresolved edge",
            action: "Confirm missing telemetry",
            triggers: [],
            affected_components: [],
          },
        ],
      },
    },
  };
}

describe("investigationHelpers", () => {
  it("joins ImpactAnswer + AnalysisIntelligence accurately without fabricating fields", () => {
    const models = buildAffectedComponentModels(makeSampleAnswer());
    assert.equal(models.length, 3);

    const checkout = models.find((m) => m.name === "checkout-worker")!;
    assert.equal(checkout.isDirect, true);
    assert.equal(checkout.riskLevel, "CRITICAL");
    assert.equal(checkout.riskScore, 85);
    assert.equal(checkout.unresolvedEvidenceCount, 1);
    assert.equal(checkout.linkedRecommendations.length, 1);
    assert.equal(checkout.shortReason, "Directly calls payments-api for checkout authorization");
  });

  it("computes risk distribution counts accurately", () => {
    const models = buildAffectedComponentModels(makeSampleAnswer());
    const dist = computeRiskDistribution(models);
    assert.deepEqual(dist, { CRITICAL: 1, HIGH: 1, MEDIUM: 0, LOW: 1, UNKNOWN: 0 });
  });

  it("filters by scope, risk, search and sorts by risk_desc / hops_asc / name_asc", () => {
    const models = buildAffectedComponentModels(makeSampleAnswer());
    const sorted = filterAndSortComponents(models, {
      search: "",
      scope: "all",
      risk: "all",
      sortBy: "risk_desc",
    });
    assert.deepEqual(
      sorted.map((s) => s.name),
      ["checkout-worker", "api-gateway", "nightly-sync"]
    );

    const directOnly = filterAndSortComponents(models, {
      search: "nightly",
      scope: "direct",
      risk: "LOW",
      sortBy: "name_asc",
    });
    assert.deepEqual(
      directOnly.map((s) => s.name),
      ["nightly-sync"]
    );
  });

  it("groups recommendations into actionable categories in workflow order", () => {
    const answer = makeSampleAnswer();
    const groups = groupRecommendationsByCategory(
      answer.intelligence!.recommendations!.recommendations
    );
    assert.deepEqual(
      groups.map((g) => g.label),
      ["Validate", "Investigate unknown dependencies"]
    );
  });
});

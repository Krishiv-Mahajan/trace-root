import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  formatConfidenceDelta,
  formatStatusLabel,
  getConfidenceBadgeClass,
  getPriorityBadgeClass,
  getRiskBadgeClass,
} from "./IntelligencePanels.tsx";

describe("IntelligencePanels helpers", () => {
  it("maps RiskLevel to badge classes including unknown values", () => {
    assert.equal(getRiskBadgeClass("CRITICAL"), "high");
    assert.equal(getRiskBadgeClass("HIGH"), "high");
    assert.equal(getRiskBadgeClass("MEDIUM"), "medium");
    assert.equal(getRiskBadgeClass("LOW"), "low");
    assert.equal(getRiskBadgeClass("UNKNOWN(99)"), "medium");
  });

  it("maps ConfidenceLevel inversely to risk colors (HIGH=green/low, LOW=red/high)", () => {
    assert.equal(getConfidenceBadgeClass("HIGH"), "low");
    assert.equal(getConfidenceBadgeClass("MEDIUM"), "medium");
    assert.equal(getConfidenceBadgeClass("LOW"), "high");
    assert.equal(getConfidenceBadgeClass("UNSPECIFIED"), "medium");
  });

  it("maps RecommendationPriority to badge classes", () => {
    assert.equal(getPriorityBadgeClass("CRITICAL"), "high");
    assert.equal(getPriorityBadgeClass("HIGH"), "high");
    assert.equal(getPriorityBadgeClass("MEDIUM"), "medium");
    assert.equal(getPriorityBadgeClass("LOW"), "low");
    assert.equal(getPriorityBadgeClass("UNKNOWN(12)"), "medium");
  });

  it("formats signed confidence deltas accurately", () => {
    assert.equal(formatConfidenceDelta(70), "+70");
    assert.equal(formatConfidenceDelta(-10), "-10");
    assert.equal(formatConfidenceDelta(0), "0");
  });

  it("formats OutputStatus labels including partial, degraded, and unknown", () => {
    assert.equal(formatStatusLabel("COMPLETE"), "Analysis Complete");
    assert.equal(formatStatusLabel("PARTIAL"), "Analysis Partial");
    assert.equal(formatStatusLabel("DEGRADED"), "Analysis Degraded");
    assert.equal(formatStatusLabel("UNSPECIFIED"), "Status Unspecified");
    assert.equal(formatStatusLabel("UNKNOWN(42)"), "Status: UNKNOWN(42)");
  });
});

import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  deriveInitialDatasetSelections,
  isCustomPs04Dataset,
  MAX_PS04_WORKBOOK_BYTES,
  shouldApplyEpochResult,
  validateWorkbookFile,
} from "./ps04ImportState.ts";
import type { Ps04DatasetResponse } from "../types.ts";

function makeDataset(overrides: Partial<Ps04DatasetResponse> = {}): Ps04DatasetResponse {
  return {
    workbook_path: "custom.xlsx",
    is_custom: true,
    summary: {
      component_count: 2,
      domain_count: 1,
      domains: ["Billing"],
      dependency_count: 1,
      telemetry_count: 0,
      change_count: 2,
      warnings_count: 0,
    },
    components: [
      { component_id: "C001", name: "api", domain: "Billing", component_type: "Service", criticality: "High", version: "1.0", owner: "team" },
      { component_id: "C002", name: "db", domain: "Billing", component_type: "DB", criticality: "High", version: "1.0", owner: "team" },
    ],
    dependencies: [],
    changes: [
      { change_id: "CH100", component_id: "C001", change_type: "Unavailable", description: "Test A", urgency: "Planned" },
      { change_id: "CH200", component_id: "C002", change_type: "Unavailable", description: "Test B", urgency: "Planned" },
    ],
    rules: [],
    warnings: [],
    ...overrides,
  };
}

describe("validateWorkbookFile", () => {
  it("accepts valid .xlsx files within size limit", () => {
    assert.equal(validateWorkbookFile({ name: "custom.xlsx", size: 4096 }), null);
    assert.equal(validateWorkbookFile({ name: "My_Workbook.XLSX", size: 1024 }), null);
  });

  it("rejects non-xlsx file extensions", () => {
    const err = validateWorkbookFile({ name: "data.csv", size: 1024 });
    assert.ok(err && err.includes(".xlsx"));
  });

  it("rejects empty files", () => {
    const err = validateWorkbookFile({ name: "empty.xlsx", size: 0 });
    assert.ok(err && err.includes("empty"));
  });

  it("rejects files exceeding 10 MiB limit", () => {
    const err = validateWorkbookFile({ name: "huge.xlsx", size: MAX_PS04_WORKBOOK_BYTES + 1 });
    assert.ok(err && err.includes("10 MiB"));
  });
});

describe("deriveInitialDatasetSelections", () => {
  it("selects new dataset changes and components cleanly", () => {
    const ds = makeDataset();
    const sel = deriveInitialDatasetSelections(ds);
    assert.equal(sel.selectedChangeId, "CH100");
    assert.equal(sel.selectedComponentId, "C001");
    assert.equal(sel.compareChangeIdA, "CH100");
    assert.equal(sel.compareChangeIdB, "CH200");
  });

  it("handles datasets with zero changes gracefully", () => {
    const ds = makeDataset({ changes: [] });
    const sel = deriveInitialDatasetSelections(ds);
    assert.equal(sel.selectedChangeId, "");
    assert.equal(sel.compareChangeIdA, "");
    assert.equal(sel.compareChangeIdB, "");
    assert.equal(sel.selectedComponentId, "C001");
  });
});

describe("isCustomPs04Dataset", () => {
  it("uses explicit is_custom metadata even when custom workbook has default filename", () => {
    assert.equal(
      isCustomPs04Dataset({ workbook_path: "PS04_Before_It_Breaks.xlsx", is_custom: true }),
      true
    );
    assert.equal(
      isCustomPs04Dataset({ workbook_path: "data/PS04_Before_It_Breaks.xlsx", is_custom: false }),
      false
    );
  });

  it("falls back to exact canonical default paths when is_custom is omitted", () => {
    assert.equal(isCustomPs04Dataset({ workbook_path: "data/PS04_Before_It_Breaks.xlsx" }), false);
    assert.equal(isCustomPs04Dataset({ workbook_path: "../data/PS04_Before_It_Breaks.xlsx" }), false);
    assert.equal(isCustomPs04Dataset({ workbook_path: "PS04_Before_It_Breaks.xlsx" }), true);
    assert.equal(isCustomPs04Dataset({ workbook_path: "custom_workbook.xlsx" }), true);
    assert.equal(isCustomPs04Dataset(null), false);
  });
});

describe("shouldApplyEpochResult (in-flight analysis & comparison guards)", () => {
  it("rejects stale in-flight analysis result after dataset switch", async () => {
    let currentEpoch = 1;
    let appliedAnalysis: string | null = null;

    const capturedEpoch = currentEpoch;
    const inflightAnalysis = Promise.resolve("stale-analysis-result");

    // Simulate dataset import/reset completing while analysis is in-flight
    currentEpoch += 1;
    appliedAnalysis = null;

    const result = await inflightAnalysis;
    if (shouldApplyEpochResult(capturedEpoch, currentEpoch)) {
      appliedAnalysis = result;
    }

    assert.equal(appliedAnalysis, null);
  });

  it("rejects stale in-flight comparison result after dataset switch", async () => {
    let currentEpoch = 1;
    let appliedComparison: string | null = null;

    const capturedEpoch = currentEpoch;
    const inflightCompare = Promise.resolve("stale-comparison-result");

    // Simulate dataset reset completing while comparison is in-flight
    currentEpoch += 1;
    appliedComparison = null;

    const result = await inflightCompare;
    if (shouldApplyEpochResult(capturedEpoch, currentEpoch)) {
      appliedComparison = result;
    }

    assert.equal(appliedComparison, null);
  });

  it("applies analysis and comparison results when epoch has not changed", () => {
    assert.equal(shouldApplyEpochResult(3, 3), true);
  });
});

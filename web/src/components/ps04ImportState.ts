import type { Ps04DatasetResponse } from "../types";

export const MAX_PS04_WORKBOOK_BYTES = 10 * 1024 * 1024; // 10 MiB

const CANONICAL_DEFAULT_WORKBOOK_PATHS = new Set([
  "data/PS04_Before_It_Breaks.xlsx",
  "../data/PS04_Before_It_Breaks.xlsx",
]);

export interface Ps04DatasetSelections {
  selectedChangeId: string;
  selectedComponentId: string;
  compareChangeIdA: string;
  compareChangeIdB: string;
}

export function validateWorkbookFile(file: { name: string; size: number }): string | null {
  const name = file.name.trim().toLowerCase();
  if (!name.endsWith(".xlsx")) {
    return "Unsupported file format. Please select an .xlsx workbook file.";
  }
  if (file.size <= 0) {
    return "The selected workbook file is empty.";
  }
  if (file.size > MAX_PS04_WORKBOOK_BYTES) {
    return "Workbook exceeds the 10 MiB upload size limit.";
  }
  return null;
}

export function deriveInitialDatasetSelections(ds: Ps04DatasetResponse): Ps04DatasetSelections {
  const changes = ds.changes ?? [];
  const components = ds.components ?? [];

  const selectedChangeId = changes.length > 0 ? changes[0].change_id : "";
  const compareChangeIdA = changes.length > 0 ? changes[0].change_id : "";
  const compareChangeIdB =
    changes.length > 1
      ? changes[1].change_id
      : changes.length === 1
      ? changes[0].change_id
      : "";
  const selectedComponentId = components.length > 0 ? components[0].component_id : "";

  return {
    selectedChangeId,
    selectedComponentId,
    compareChangeIdA,
    compareChangeIdB,
  };
}

export function isCustomPs04Dataset(
  dataset: Pick<Ps04DatasetResponse, "is_custom" | "workbook_path"> | null | undefined
): boolean {
  if (!dataset) return false;
  if (typeof dataset.is_custom === "boolean") {
    return dataset.is_custom;
  }
  if (!dataset.workbook_path) return false;
  return !CANONICAL_DEFAULT_WORKBOOK_PATHS.has(dataset.workbook_path);
}

export function shouldApplyEpochResult(capturedEpoch: number, currentEpoch: number): boolean {
  return capturedEpoch === currentEpoch;
}

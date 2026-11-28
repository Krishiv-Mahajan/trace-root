import { connectedNodeIds } from "../utils/graphHighlight";
import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  CheckCircle,
  Info,
  Play,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  Upload,
  X,
} from "lucide-react";
import {
  analyzePs04Change,
  getPs04Dataset,
  importPs04Workbook,
  resetPs04Workbook,
} from "../api/client";
import { summarizePs04BlastRadiusByDomain } from "./ps04Summary";
import { buildPs04ImpactReport } from "./ps04Report";
import {
  buildPs04Comparison,
  canCompareChanges,
  type Ps04ChangeSideSummary,
} from "./ps04Comparison";
import {
  deriveInitialDatasetSelections,
  isCustomPs04Dataset,
  shouldApplyEpochResult,
  validateWorkbookFile,
} from "./ps04ImportState";
import type {
  Ps04AnalyzeResponse,
  Ps04Component,
  Ps04DatasetResponse,
  Ps04Exposure,
} from "../types";

const PS04_CHANGE_TYPES = [
  "Unavailable",
  "API incompatible",
  "Auth incompatible",
  "Event incompatible",
  "Schema incompatible",
] as const;

function ps04RiskBadgeClass(risk: string): "high" | "medium" | "uncertain" {
  switch (risk) {
    case "High":
      return "high";
    case "Degraded":
      return "medium";
    case "Uncertain":
    default:
      return "uncertain";
  }
}

function ps04RiskColor(risk: string): string {
  switch (risk) {
    case "High":
      return "#C81E1E";
    case "Degraded":
      return "#B45309";
    default:
      return "#71717A";
  }
}

function formatDelta(a: number, b: number, unit = ""): string {
  const diff = a - b;
  if (diff === 0) return "0";
  const sign = diff > 0 ? "+" : "";
  return `${sign}${diff}${unit}`;
}

// ── Layered SVG Propagation Graph ───────────────────────────────────────────

function AnalysisLoading({ subject }: { subject: string }) {
  return (
    <div className="ps04-loading" role="status">
      <span className="ps04-spinner" aria-hidden="true" />
      <strong>Analysing {subject}</strong>
      <div>Applying rules R1 to R6 to the workbook dependencies…</div>
    </div>
  );
}

type AnalysisRequest = Parameters<typeof analyzePs04Change>[0];

const MIN_LOADING_VISIBLE_MS = 1000;

function withVisibleLoading<T>(request: Promise<T>): Promise<T> {
  // Run the timer alongside the request so slower responses incur no extra wait.
  const minimum = new Promise<void>((resolve) => setTimeout(resolve, MIN_LOADING_VISIBLE_MS));
  return request.finally(() => minimum);
}

const Ps04PropagationGraph: React.FC<{
  analysis: Ps04AnalyzeResponse;
  selectedId: string | null;
  onSelectNode: (componentId: string) => void;
}> = ({ analysis, selectedId, onSelectNode }) => {
  const [zoom, setZoom] = useState(1);
  const [hoveredNodeId, setHoveredNodeId] = useState<string | null>(null);

  const layout = useMemo(() => {
    const exposures = analysis.exposures;
    const byHop = new Map<number, Ps04Exposure[]>();
    for (const exp of exposures) {
      const list = byHop.get(exp.hops) ?? [];
      list.push(exp);
      byHop.set(exp.hops, list);
    }

    const hopsList = Array.from(byHop.keys()).sort((a, b) => a - b);
    const maxPerCol = Math.max(1, ...Array.from(byHop.values()).map((l) => l.length));
    const colW = 220;
    const rowH = 68;
    const padX = 32;
    const padY = 32;
    const nodeW = 156;
    const nodeH = 46;

    const width = Math.max(600, padX * 2 + hopsList.length * colW);
    const height = Math.max(260, padY * 2 + maxPerCol * rowH);

    const pos = new Map<string, { x: number; y: number; exp: Ps04Exposure }>();
    hopsList.forEach((hop, colIdx) => {
      const items = byHop.get(hop) ?? [];
      const colTotalH = items.length * rowH;
      const startY = (height - colTotalH) / 2 + (rowH - nodeH) / 2;
      items.forEach((exp, rowIdx) => {
        pos.set(exp.component_id, {
          x: padX + colIdx * colW,
          y: startY + rowIdx * rowH,
          exp,
        });
      });
    });

    const edgeMap = new Map<
      string,
      {
        edgeId: string;
        from: string;
        to: string;
        label: string;
        risk: string;
        isUncertain: boolean;
      }
    >();

    const critSet = new Set(analysis.critical_path?.path ?? []);
    for (const exp of exposures) {
      for (const pe of exp.path_edges) {
        const d = pe.dependency;
        if (!edgeMap.has(d.edge_id) && pos.has(d.provider_id) && pos.has(d.consumer_id)) {
          const isUncertain =
            d.strength === "Unknown" || d.evidence === "Inferred" || d.evidence === "";
          const edgeRisk =
            d.strength === "Hard" && !isUncertain
              ? "High"
              : d.strength === "Soft" && !isUncertain
              ? "Degraded"
              : "Uncertain";
          edgeMap.set(d.edge_id, {
            edgeId: d.edge_id,
            from: d.provider_id,
            to: d.consumer_id,
            label: `${d.edge_id} · ${d.contract_type || "—"}`,
            risk: edgeRisk,
            isUncertain,
          });
        }
      }
    }

    return { width, height, nodeW, nodeH, pos, edges: Array.from(edgeMap.values()), critSet };
  }, [analysis]);

  const hoveredId = hoveredNodeId && layout.pos.has(hoveredNodeId) ? hoveredNodeId : null;
  const activeId = hoveredId ?? (selectedId && layout.pos.has(selectedId) ? selectedId : null);
  const highlightedNodes = useMemo(() => connectedNodeIds(activeId, layout.edges), [activeId, layout.edges]);

  return (
    <div className="ps04-graph-panel">
      <div className="graph-header">
        <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
          <span className="graph-header-label">Propagation Graph</span>
          <span style={{ fontSize: 12, fontFamily: "var(--font-mono)", color: "var(--text-dim)" }}>
            {analysis.exposures.length} nodes · {layout.edges.length} edges
          </span>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
          <div style={{ display: "flex", gap: 10, fontSize: 11, color: "var(--text-secondary)" }}>
            <span style={{ color: "#C81E1E" }}>● High (Hard)</span>
            <span style={{ color: "#B45309" }}>● Degraded (Soft)</span>
            <span style={{ color: "#71717A" }}>┈ Uncertain</span>
          </div>
          <div className="ps04-graph-float-ctrls">
            <button
              type="button"
              className="graph-ctrl-btn"
              onClick={() => setZoom((z) => Math.max(0.6, +(z - 0.15).toFixed(2)))}
              aria-label="Zoom out graph"
              title="Zoom out"
            >
              −
            </button>
            <button
              type="button"
              className="graph-ctrl-btn"
              onClick={() => setZoom(1)}
              aria-label="Reset graph zoom"
              title="Reset zoom"
            >
              {Math.round(zoom * 100)}%
            </button>
            <button
              type="button"
              className="graph-ctrl-btn"
              onClick={() => setZoom((z) => Math.min(1.8, +(z + 0.15).toFixed(2)))}
              aria-label="Zoom in graph"
              title="Zoom in"
            >
              +
            </button>
          </div>
        </div>
      </div>

      <div className="ps04-graph-canvas">
        <svg
          viewBox={`0 0 ${layout.width} ${layout.height}`}
          style={{
            display: "block",
            width: `${Math.round(zoom * 100)}%`,
            minWidth: "100%",
            height: "auto",
          }}
          role="img"
          aria-label="PS-04 dependency propagation graph"
        >
          <defs>
            <marker id="ps04-arrow-high" markerWidth="8" markerHeight="6" refX="7" refY="3" orient="auto">
              <polygon points="0 0, 8 3, 0 6" fill="#C81E1E" />
            </marker>
            <marker id="ps04-arrow-deg" markerWidth="8" markerHeight="6" refX="7" refY="3" orient="auto">
              <polygon points="0 0, 8 3, 0 6" fill="#B45309" />
            </marker>
            <marker id="ps04-arrow-unc" markerWidth="8" markerHeight="6" refX="7" refY="3" orient="auto">
              <polygon points="0 0, 8 3, 0 6" fill="#71717A" />
            </marker>
            <marker id="ps04-arrow-highlight" markerWidth="8" markerHeight="6" refX="7" refY="3" orient="auto">
              <polygon points="0 0, 8 3, 0 6" fill="#1F1F23" />
            </marker>
          </defs>

          {/* Edges — critical path emphasized, non-critical kept clearly readable */}
          {layout.edges.map((e) => {
            const fromPos = layout.pos.get(e.from);
            const toPos = layout.pos.get(e.to);
            if (!fromPos || !toPos) return null;
            const x1 = fromPos.x + layout.nodeW;
            const y1 = fromPos.y + layout.nodeH / 2;
            const x2 = toPos.x;
            const y2 = toPos.y + layout.nodeH / 2;
            const highlighted = activeId === e.from || activeId === e.to;
            const isCrit = layout.critSet.has(e.edgeId);
            const color = ps04RiskColor(e.risk);
            const marker =
              e.risk === "High"
                ? "url(#ps04-arrow-high)"
                : e.risk === "Degraded"
                ? "url(#ps04-arrow-deg)"
                : "url(#ps04-arrow-unc)";
            const midX = (x1 + x2) / 2;
            const midY = (y1 + y2) / 2;

            return (
              <g key={e.edgeId} opacity={activeId ? (highlighted ? 1 : 0.2) : 1} style={{ transition: "opacity 0.15s" }}>
                <path
                  d={`M ${x1} ${y1} C ${midX} ${y1}, ${midX} ${y2}, ${x2} ${y2}`}
                  fill="none"
                  stroke={highlighted ? "#1F1F23" : color}
                  strokeWidth={highlighted ? 2 : isCrit ? 2.3 : 1.4}
                  strokeDasharray={e.isUncertain ? "4 3" : undefined}
                  markerEnd={highlighted ? "url(#ps04-arrow-highlight)" : marker}
                  opacity={activeId ? 1 : isCrit ? 0.95 : 0.72}
                />
                <rect
                  x={midX - 44}
                  y={midY - 14}
                  width={88}
                  height={14}
                  rx={3}
                  fill="#FFFFFF"
                  stroke="#E6E6EB"
                  strokeWidth={0.8}
                />
                <text
                  x={midX}
                  y={midY - 4}
                  textAnchor="middle"
                  fill="#5F6068"
                  fontSize={8.5}
                  fontFamily="var(--font-mono)"
                >
                  {e.label}
                </text>
              </g>
            );
          })}

          {/* Nodes — opaque white surfaces */}
          {Array.from(layout.pos.values()).map(({ x, y, exp }) => {
            const isRoot = exp.hops === 0;
            const isSelected = selectedId === exp.component_id;
            const isHovered = hoveredId === exp.component_id;
            const border = isSelected || isHovered ? "#1F1F23" : ps04RiskColor(exp.risk);

            return (
              <g
                key={exp.component_id}
                transform={`translate(${x}, ${y})`}
                onClick={() => onSelectNode(exp.component_id)}
                onMouseEnter={() => setHoveredNodeId(exp.component_id)}
                onMouseLeave={() => setHoveredNodeId((id) => id === exp.component_id ? null : id)}
                opacity={!activeId || highlightedNodes.has(exp.component_id) ? 1 : 0.25}
                style={{ cursor: "pointer", transition: "opacity 0.15s" }}
              >
                <title>{`${exp.component_id} — ${exp.component_name}\nDomain: ${exp.domain} · Hop: ${exp.hops} · Risk: ${exp.risk}`}</title>
                <rect
                  width={layout.nodeW}
                  height={layout.nodeH}
                  rx={5}
                  fill={isRoot ? "#FEF2F2" : "#FFFFFF"}
                  stroke={border}
                  strokeWidth={isHovered ? 2.5 : isSelected || isRoot ? 2 : 1.2}
                />
                <text
                  x={10}
                  y={18}
                  fill="#1F1F23"
                  fontSize={11}
                  fontWeight={600}
                  fontFamily="var(--font-mono)"
                >
                  {exp.component_id} {isRoot ? "(ROOT)" : `· H${exp.hops}`}
                </text>
                <text
                  x={10}
                  y={34}
                  fill="#5F6068"
                  fontSize={9.5}
                  fontFamily="var(--font-mono)"
                >
                  {exp.component_name.length > 20
                    ? `${exp.component_name.slice(0, 19)}…`
                    : exp.component_name}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
    </div>
  );
};

// ── Synchronized Comparison Detail Column ───────────────────────────────────

const Ps04ComparisonColumn: React.FC<{
  label: string;
  side: Ps04ChangeSideSummary;
}> = ({ label, side }) => {
  const MAX_RECS = 6;
  const shownRecs = side.recommendations.slice(0, MAX_RECS);
  const extraRecs = Math.max(0, side.recommendations.length - shownRecs.length);

  return (
    <div
      style={{
        background: "var(--bg-surface)",
        border: "1px solid var(--border)",
        borderRadius: "var(--radius-md)",
        boxShadow: "var(--shadow-sm)",
        padding: "16px 18px",
        display: "flex",
        flexDirection: "column",
        gap: 14,
      }}
    >
      {/* Target Header */}
      <div style={{ borderBottom: "1px solid var(--border)", paddingBottom: 12 }}>
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            gap: 8,
            marginBottom: 4,
          }}
        >
          <span
            style={{
              fontSize: 11,
              fontWeight: 600,
              fontFamily: "var(--font-mono)",
              color: "var(--text-secondary)",
            }}
          >
            {label} · {side.change_id}
          </span>
          <span style={{ fontSize: 12, color: "var(--text-dim)", fontFamily: "var(--font-mono)" }}>
            {side.change_type} ({side.urgency})
          </span>
        </div>
        <div style={{ fontSize: 15, fontWeight: 600, fontFamily: "var(--font-mono)", color: "var(--text-primary)" }}>
          {side.root_component
            ? `${side.root_component.component_id} — ${side.root_component.name}`
            : "Changed Component"}
        </div>
        {side.root_component && (
          <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 2 }}>
            Domain: {side.root_component.domain || "—"} · Type: {side.root_component.component_type || "—"} · Criticality:{" "}
            {side.root_component.criticality || "—"}
          </div>
        )}
        {side.description && (
          <div style={{ fontSize: 13, color: "var(--text-secondary)", marginTop: 6 }}>
            {side.description}
          </div>
        )}
      </div>

      {/* Critical Path */}
      <div>
        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6, textTransform: "uppercase", letterSpacing: "0.04em" }}>
          Critical Path
        </div>
        {side.critical_path ? (
          <div style={{ fontSize: 12 }}>
            <span className={`risk-badge ${ps04RiskBadgeClass(side.critical_path.risk)}`}>
              {side.critical_path.risk}
            </span>
            <div style={{ fontFamily: "var(--font-mono)", marginTop: 6, color: "var(--text-primary)" }}>
              {side.critical_path.path.join(" → ")}
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 4 }}>
              Affects: {side.critical_path.affected_components.join(", ")}
            </div>
          </div>
        ) : (
          <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
            None (zero downstream dependents).
          </div>
        )}
      </div>

      {/* Affected Domains */}
      <div style={{ borderTop: "1px solid var(--border)", paddingTop: 12 }}>
        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6, textTransform: "uppercase", letterSpacing: "0.04em" }}>
          Affected Domains ({side.affected_domains.length})
        </div>
        {side.affected_domains.length === 0 ? (
          <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
            No downstream domains exposed (zero-impact).
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12 }}>
            {side.affected_domains.map((d) => (
              <div key={d.domain} style={{ display: "flex", justifyContent: "space-between", fontFamily: "var(--font-mono)" }}>
                <span>{d.domain}</span>
                <span style={{ color: "var(--text-secondary)" }}>
                  {d.total} ({d.high}H / {d.degraded}D / {d.uncertain}U)
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Top Recommendations */}
      <div style={{ borderTop: "1px solid var(--border)", paddingTop: 12 }}>
        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6, textTransform: "uppercase", letterSpacing: "0.04em" }}>
          Recommendations ({side.recommendations.length})
        </div>
        {shownRecs.length === 0 ? (
          <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>No recommendations available.</div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 6, fontSize: 12 }}>
            {shownRecs.map((rec) => (
              <div
                key={rec.component_id}
                style={{
                  padding: "7px 10px",
                  background: "var(--bg-subtle)",
                  border: "1px solid var(--border)",
                  borderRadius: "var(--radius-sm)",
                }}
              >
                <strong style={{ fontFamily: "var(--font-mono)" }}>{rec.component_id}</strong>{" "}
                <span style={{ color: "var(--text-dim)" }}>({rec.risk}):</span>{" "}
                <span style={{ color: "var(--text-secondary)" }}>{rec.recommendation}</span>
              </div>
            ))}
            {extraRecs > 0 && (
              <div style={{ fontSize: 11, color: "var(--text-dim)" }}>
                +{extraRecs} additional recommendation(s).
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
};

// ── Main PS-04 Demo Page ────────────────────────────────────────────────────

export const Ps04DemoPage: React.FC = () => {
  const [dataset, setDataset] = useState<Ps04DatasetResponse | null>(null);
  const [loadingDataset, setLoadingDataset] = useState(true);
  const [datasetError, setDatasetError] = useState<string | null>(null);

  const [mode, setMode] = useState<"practice" | "adhoc" | "compare">("practice");
  const [selectedChangeId, setSelectedChangeId] = useState<string>("");
  const [selectedComponentId, setSelectedComponentId] = useState<string>("");
  const [selectedChangeType, setSelectedChangeType] = useState<string>("Unavailable");
  const [domainFilter, setDomainFilter] = useState<string>("ALL");

  const [compareChangeIdA, setCompareChangeIdA] = useState<string>("");
  const [compareChangeIdB, setCompareChangeIdB] = useState<string>("");
  const [comparing, setComparing] = useState(false);
  const [lastComparison, setLastComparison] = useState<[string, string] | null>(null);
  const [compareError, setCompareError] = useState<string | null>(null);
  const [comparePair, setComparePair] = useState<{
    a: Ps04AnalyzeResponse;
    b: Ps04AnalyzeResponse;
  } | null>(null);

  const [analyzing, setAnalyzing] = useState(false);
  const [lastAnalysis, setLastAnalysis] = useState<AnalysisRequest | null>(null);
  const [analysisError, setAnalysisError] = useState<string | null>(null);
  const [analysis, setAnalysis] = useState<Ps04AnalyzeResponse | null>(null);

  const [activeTab, setActiveTab] = useState<"impacts" | "report" | "rules" | "catalog">("impacts");
  const [selectedCompId, setSelectedCompId] = useState<string | null>(null);
  const [impactRiskFilter, setImpactRiskFilter] = useState<string>("ALL");
  const [impactDomainFilter, setImpactDomainFilter] = useState<string>("ALL");
  const [impactSearch, setImpactSearch] = useState<string>("");

  const [importingWorkbook, setImportingWorkbook] = useState(false);
  const [resettingWorkbook, setResettingWorkbook] = useState(false);
  const [importError, setImportError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const datasetEpochRef = useRef(0);

  const applyActivatedDataset = (ds: Ps04DatasetResponse) => {
    datasetEpochRef.current += 1;
    const sel = deriveInitialDatasetSelections(ds);
    setDataset(ds);
    setSelectedChangeId(sel.selectedChangeId);
    setSelectedComponentId(sel.selectedComponentId);
    setCompareChangeIdA(sel.compareChangeIdA);
    setCompareChangeIdB(sel.compareChangeIdB);
    setAnalyzing(false);
    setComparing(false);
    setLastAnalysis(null);
    setLastComparison(null);
    setAnalysis(null);
    setAnalysisError(null);
    setComparePair(null);
    setCompareError(null);
    setSelectedCompId(null);
    setImpactRiskFilter("ALL");
    setImpactDomainFilter("ALL");
    setImpactSearch("");
    setDomainFilter("ALL");
    setActiveTab("impacts");
  };

  const loadDataset = async () => {
    setLoadingDataset(true);
    setDatasetError(null);
    try {
      const ds = await getPs04Dataset();
      setDataset(ds);
      const sel = deriveInitialDatasetSelections(ds);
      if (!selectedChangeId) setSelectedChangeId(sel.selectedChangeId);
      if (!compareChangeIdA) setCompareChangeIdA(sel.compareChangeIdA);
      if (!compareChangeIdB) setCompareChangeIdB(sel.compareChangeIdB);
      if (!selectedComponentId) setSelectedComponentId(sel.selectedComponentId);
    } catch (err) {
      setDatasetError(err instanceof Error ? err.message : "Failed to load PS-04 workbook");
    } finally {
      setLoadingDataset(false);
    }
  };

  const handleImportFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;

    const validationErr = validateWorkbookFile(file);
    if (validationErr) {
      setImportError(validationErr);
      return;
    }

    setImportingWorkbook(true);
    setImportError(null);
    try {
      const nextDs = await importPs04Workbook(file);
      applyActivatedDataset(nextDs);
    } catch (err) {
      setImportError(err instanceof Error ? err.message : "Failed to import workbook");
    } finally {
      setImportingWorkbook(false);
    }
  };

  const handleResetToDefault = async () => {
    setResettingWorkbook(true);
    setImportError(null);
    try {
      const defaultDs = await resetPs04Workbook();
      applyActivatedDataset(defaultDs);
    } catch (err) {
      setImportError(err instanceof Error ? err.message : "Failed to reset to default workbook");
    } finally {
      setResettingWorkbook(false);
    }
  };

  useEffect(() => {
    loadDataset();
  }, []);

  const runAnalysis = async (req: AnalysisRequest) => {
    if (analyzing) return;
    setLastAnalysis(req);
    setAnalysis(null);
    const epoch = datasetEpochRef.current;
    setAnalyzing(true);
    setAnalysisError(null);
    setSelectedCompId(null);
    setImpactDomainFilter("ALL");
    try {
      const res = await withVisibleLoading(analyzePs04Change(req));
      if (!shouldApplyEpochResult(epoch, datasetEpochRef.current)) return;
      setAnalysis(res);
      setActiveTab("impacts");
    } catch (err) {
      if (!shouldApplyEpochResult(epoch, datasetEpochRef.current)) return;
      setAnalysisError(err instanceof Error ? err.message : "PS-04 analysis failed");
      setAnalysis(null);
    } finally {
      if (shouldApplyEpochResult(epoch, datasetEpochRef.current)) {
        setAnalyzing(false);
      }
    }
  };

  const runComparison = async (idA: string, idB: string) => {
    if (comparing || !canCompareChanges(idA, idB)) return;
    setLastComparison([idA, idB]);
    setComparePair(null);
    const epoch = datasetEpochRef.current;
    setComparing(true);
    setCompareError(null);
    try {
      const [a, b] = await withVisibleLoading(Promise.allSettled([
        analyzePs04Change({ change_id: idA }),
        analyzePs04Change({ change_id: idB }),
      ]));
      if (!shouldApplyEpochResult(epoch, datasetEpochRef.current)) return;
      if (a.status === "rejected") throw a.reason;
      if (b.status === "rejected") throw b.reason;
      setComparePair({ a: a.value, b: b.value });
    } catch (err) {
      if (!shouldApplyEpochResult(epoch, datasetEpochRef.current)) return;
      setCompareError(err instanceof Error ? err.message : "PS-04 comparison failed");
      setComparePair(null);
    } finally {
      if (shouldApplyEpochResult(epoch, datasetEpochRef.current)) {
        setComparing(false);
      }
    }
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (mode === "practice") {
      if (!selectedChangeId) return;
      runAnalysis({ change_id: selectedChangeId });
    } else if (mode === "adhoc") {
      if (!selectedComponentId) return;
      runAnalysis({ component_id: selectedComponentId, change_type: selectedChangeType });
    } else {
      runComparison(compareChangeIdA, compareChangeIdB);
    }
  };

  const selectedPracticeChange = useMemo(
    () => dataset?.changes.find((c) => c.change_id === selectedChangeId) ?? null,
    [dataset, selectedChangeId]
  );

  const filteredComponents = useMemo(() => {
    if (!dataset) return [];
    if (domainFilter === "ALL") return dataset.components;
    return dataset.components.filter((c) => c.domain === domainFilter);
  }, [dataset, domainFilter]);

  const handleSimulateComponent = (comp: Ps04Component) => {
    setMode("adhoc");
    setSelectedComponentId(comp.component_id);
    runAnalysis({ component_id: comp.component_id, change_type: selectedChangeType });
  };

  const selectedExposure = useMemo(() => {
    if (!analysis || !selectedCompId) return null;
    return analysis.exposures.find((e) => e.component_id === selectedCompId) ?? null;
  }, [analysis, selectedCompId]);

  const domainSummary = useMemo(() => {
    if (!analysis) return null;
    return summarizePs04BlastRadiusByDomain(
      analysis.exposures,
      dataset?.summary?.domains ?? []
    );
  }, [analysis, dataset]);

  const handleSelectComponentFromGraphOrPath = (componentId: string) => {
    setSelectedCompId(componentId);
    setActiveTab("impacts");
  };

  return (
    <div className="investigate-page">
      <div className="ps04-no-print">
        {/* Compact Header + Inline Dataset Provenance */}
        <div className="ps04-header-row">
          <div>
            <div className="page-section-label">INNOVEDAM 2026 · PS-04 Demo</div>
            <h1 className="page-heading" style={{ marginBottom: 2 }}>
              PS-04 Workbook Simulation
            </h1>
            <p className="page-subtitle" style={{ marginBottom: 0 }}>
              Deterministic dependency impact analysis (R1–R6) across workbook scenarios and components.
            </p>
          </div>

          <div className="ps04-provenance">
            {dataset?.summary && (
              <>
                <span style={{ fontFamily: "var(--font-mono)", fontWeight: 500, color: "var(--text-primary)" }}>
                  {dataset.workbook_path}
                </span>
                <span>·</span>
                <span>{dataset.summary.component_count} components</span>
                <span>·</span>
                <span>{dataset.summary.dependency_count} edges</span>
                {dataset.summary.warnings_count > 0 && (
                  <>
                    <span>·</span>
                    <button
                      type="button"
                      onClick={() => {
                        if (mode === "compare") setMode("practice");
                        setActiveTab("rules");
                      }}
                      className="risk-badge medium"
                      style={{ cursor: "pointer", border: "none" }}
                    >
                      {dataset.summary.warnings_count} warnings
                    </button>
                  </>
                )}
              </>
            )}

            <input
              ref={fileInputRef}
              type="file"
              accept=".xlsx"
              onChange={handleImportFile}
              style={{ display: "none" }}
              aria-label="Upload PS-04 workbook file"
            />
            <button
              type="button"
              className="btn-secondary"
              disabled={importingWorkbook || resettingWorkbook}
              onClick={() => fileInputRef.current?.click()}
              title="Import a custom PS-04 .xlsx workbook"
            >
              <Upload size={13} />
              {importingWorkbook ? "Importing…" : "Import Workbook"}
            </button>

            {isCustomPs04Dataset(dataset) && (
              <button
                type="button"
                className="btn-secondary"
                disabled={importingWorkbook || resettingWorkbook}
                onClick={handleResetToDefault}
                title="Restore bundled PS04_Before_It_Breaks.xlsx"
              >
                <RotateCcw size={13} />
                {resettingWorkbook ? "Resetting…" : "Reset to Default"}
              </button>
            )}
          </div>
        </div>

        {importError && (
          <div className="callout callout-danger" style={{ marginBottom: 16 }}>
            <ShieldAlert size={18} style={{ flexShrink: 0 }} />
            <div style={{ flex: 1 }}>
              <strong>Workbook Import Error:</strong> {importError}
            </div>
            <button
              type="button"
              className="graph-ctrl-btn"
              onClick={() => setImportError(null)}
              aria-label="Dismiss import error"
            >
              <X size={13} />
            </button>
          </div>
        )}

        {loadingDataset ? (
          <div className="ps04-command-bar" style={{ fontSize: 13, color: "var(--text-secondary)" }}>
            Loading official PS-04 workbook from backend…
          </div>
        ) : datasetError ? (
          <div className="callout callout-danger" style={{ marginBottom: 16 }}>
            <ShieldAlert size={18} />
            <div style={{ flex: 1 }}>
              <strong>PS-04 Dataset Unavailable:</strong> {datasetError}
            </div>
            <button type="button" className="btn-secondary" onClick={loadDataset}>
              <RefreshCw size={12} /> Retry
            </button>
          </div>
        ) : null}

        {/* Unified Simulation Command Bar */}
        {dataset && (
          <form className="ps04-command-bar" onSubmit={handleSubmit}>
            <div className="ps04-command-row">
              <div className="ps04-segmented" role="tablist" aria-label="Simulation mode">
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === "practice"}
                  className={`ps04-seg-btn${mode === "practice" ? " active" : ""}`}
                  onClick={() => setMode("practice")}
                >
                  Practice ({dataset.changes.length})
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === "adhoc"}
                  className={`ps04-seg-btn${mode === "adhoc" ? " active" : ""}`}
                  onClick={() => setMode("adhoc")}
                >
                  Ad-Hoc ({dataset.components.length})
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === "compare"}
                  className={`ps04-seg-btn${mode === "compare" ? " active" : ""}`}
                  onClick={() => setMode("compare")}
                >
                  Compare
                </button>
              </div>

              {mode === "practice" ? (
                <>
                  <select
                    id="ps04-change-select"
                    aria-label="Select practice change"
                    className="resource-search-input"
                    style={{ flex: "1 1 320px", paddingLeft: 10 }}
                    value={selectedChangeId}
                    onChange={(e) => setSelectedChangeId(e.target.value)}
                  >
                    {dataset.changes.map((c) => (
                      <option key={c.change_id} value={c.change_id}>
                        {c.change_id} · {c.component_id} · {c.change_type} ({c.urgency})
                      </option>
                    ))}
                  </select>
                  <button type="submit" className="btn-primary" disabled={analyzing || !selectedChangeId}>
                    <Play size={13} /> {analyzing ? "Analysing…" : "Run Simulation"}
                  </button>
                </>
              ) : mode === "adhoc" ? (
                <>
                  <select
                    id="ps04-comp-select"
                    aria-label="Target component"
                    className="resource-search-input"
                    style={{ flex: "1 1 240px", paddingLeft: 10 }}
                    value={selectedComponentId}
                    onChange={(e) => setSelectedComponentId(e.target.value)}
                  >
                    {dataset.components.map((c) => (
                      <option key={c.component_id} value={c.component_id}>
                        {c.component_id} · {c.name} ({c.domain})
                      </option>
                    ))}
                  </select>
                  <select
                    id="ps04-type-select"
                    aria-label="Change type"
                    className="resource-search-input"
                    style={{ flex: "0 1 200px", paddingLeft: 10 }}
                    value={selectedChangeType}
                    onChange={(e) => setSelectedChangeType(e.target.value)}
                  >
                    {PS04_CHANGE_TYPES.map((ct) => (
                      <option key={ct} value={ct}>
                        {ct}
                      </option>
                    ))}
                  </select>
                  <button type="submit" className="btn-primary" disabled={analyzing || !selectedComponentId}>
                    <Play size={13} /> {analyzing ? "Analysing…" : "Run Simulation"}
                  </button>
                </>
              ) : (
                <>
                  <select
                    id="ps04-compare-a"
                    aria-label="Change A"
                    className="resource-search-input"
                    style={{ flex: "1 1 220px", paddingLeft: 10 }}
                    value={compareChangeIdA}
                    disabled={comparing}
                    onChange={(e) => {
                      setCompareChangeIdA(e.target.value);
                      setComparePair(null);
                      setCompareError(null);
                    }}
                  >
                    {dataset.changes.map((c) => (
                      <option key={c.change_id} value={c.change_id}>
                        A: {c.change_id} · {c.component_id} · {c.change_type}
                      </option>
                    ))}
                  </select>
                  <select
                    id="ps04-compare-b"
                    aria-label="Change B"
                    className="resource-search-input"
                    style={{ flex: "1 1 220px", paddingLeft: 10 }}
                    value={compareChangeIdB}
                    disabled={comparing}
                    onChange={(e) => {
                      setCompareChangeIdB(e.target.value);
                      setComparePair(null);
                      setCompareError(null);
                    }}
                  >
                    {dataset.changes.map((c) => (
                      <option key={c.change_id} value={c.change_id}>
                        B: {c.change_id} · {c.component_id} · {c.change_type}
                      </option>
                    ))}
                  </select>
                  <button
                    type="submit"
                    className="btn-primary"
                    disabled={comparing || !canCompareChanges(compareChangeIdA, compareChangeIdB)}
                  >
                    <Play size={13} /> {comparing ? "Analysing…" : "Compare Changes"}
                  </button>
                </>
              )}
            </div>

            {mode === "practice" && selectedPracticeChange && (
              <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                <strong style={{ fontFamily: "var(--font-mono)", color: "var(--text-primary)" }}>
                  {selectedPracticeChange.change_id}:
                </strong>{" "}
                {selectedPracticeChange.description}
              </div>
            )}

            {mode === "compare" && compareChangeIdA && compareChangeIdA === compareChangeIdB && (
              <div style={{ fontSize: 12, color: "var(--status-warn)" }}>
                Select two different practice changes to compare.
              </div>
            )}
          </form>
        )}

        {mode !== "compare" && analyzing && lastAnalysis && (
          <AnalysisLoading subject={
            lastAnalysis.change_id
              ? lastAnalysis.change_id
              : `${lastAnalysis.component_id} · ${lastAnalysis.change_type}`
          } />
        )}

        {mode !== "compare" && analysisError && (
          <div className="callout callout-danger" role="alert" style={{ marginBottom: 16 }}>
            <ShieldAlert size={18} />
            <span>{analysisError}</span>
            {lastAnalysis && <button type="button" className="btn-secondary" onClick={() => runAnalysis(lastAnalysis)}>Retry</button>}
          </div>
        )}

        {/* ── Comparison Workspace ── */}
        {mode === "compare" && (
          <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
            {compareError && (
              <div className="callout callout-danger" role="alert">
                <ShieldAlert size={18} />
                <span>{compareError}</span>
                {lastComparison && <button type="button" className="btn-secondary" onClick={() => runComparison(...lastComparison)}>Retry</button>}
              </div>
            )}

            {comparing && lastComparison && (
              <AnalysisLoading subject={`${lastComparison[0]} and ${lastComparison[1]}`} />
            )}

            {!comparing && !compareError && !comparePair && (
              <div className="empty-state">
                <div className="empty-state-title">Select Two Practice Changes</div>
                <div className="empty-state-sub">
                  Choose Change A and Change B in the command bar above, then click Compare Changes to inspect their delta matrix and blast radius side-by-side.
                </div>
              </div>
            )}

            {!comparing && comparePair && (() => {
              const cmp = buildPs04Comparison(
                comparePair.a,
                comparePair.b,
                dataset?.summary?.domains ?? []
              );
              return (
                <>
                  {/* Delta Matrix */}
                  <div
                    style={{
                      background: "var(--bg-surface)",
                      border: "1px solid var(--border)",
                      borderRadius: "var(--radius-md)",
                      boxShadow: "var(--shadow-sm)",
                      overflow: "hidden",
                    }}
                  >
                    <div
                      style={{
                        padding: "10px 16px",
                        borderBottom: "1px solid var(--border)",
                        background: "var(--bg-subtle)",
                        fontSize: 11,
                        fontWeight: 600,
                        color: "var(--text-secondary)",
                        textTransform: "uppercase",
                        letterSpacing: "0.06em",
                      }}
                    >
                      Delta Matrix · {cmp.a.change_id} vs {cmp.b.change_id}
                    </div>

                    {cmp.insights.both_zero_impact && (
                      <div className="callout callout-info" style={{ margin: "12px 16px 0", fontSize: 12 }}>
                        <Info size={16} />
                        <span>Both selected changes have zero downstream dependents under R1–R2.</span>
                      </div>
                    )}

                    <div style={{ overflowX: "auto" }}>
                      <table className="impact-table">
                        <thead>
                          <tr>
                            <th>Metric</th>
                            <th style={{ textAlign: "right" }}>Change A ({cmp.a.change_id})</th>
                            <th style={{ textAlign: "right" }}>Change B ({cmp.b.change_id})</th>
                            <th style={{ textAlign: "right" }}>Delta (A − B)</th>
                            <th>Deterministic Summary</th>
                          </tr>
                        </thead>
                        <tbody>
                          <tr>
                            <td style={{ fontWeight: 500 }}>Exposed Components</td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)" }}>
                              {cmp.a.summary.total_exposed} ({cmp.a.summary.direct_count}D/{cmp.a.summary.indirect_count}I)
                            </td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)" }}>
                              {cmp.b.summary.total_exposed} ({cmp.b.summary.direct_count}D/{cmp.b.summary.indirect_count}I)
                            </td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontWeight: 600 }}>
                              {formatDelta(cmp.a.summary.total_exposed, cmp.b.summary.total_exposed)}
                            </td>
                            <td style={{ color: "var(--text-secondary)" }}>{cmp.insights.exposed_text}</td>
                          </tr>
                          <tr>
                            <td style={{ fontWeight: 500 }}>High Risk</td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", color: "var(--risk-high)" }}>
                              {cmp.a.summary.high_risk_count}
                            </td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", color: "var(--risk-high)" }}>
                              {cmp.b.summary.high_risk_count}
                            </td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontWeight: 600 }}>
                              {formatDelta(cmp.a.summary.high_risk_count, cmp.b.summary.high_risk_count)}
                            </td>
                            <td style={{ color: "var(--text-secondary)" }}>{cmp.insights.high_risk_text}</td>
                          </tr>
                          <tr>
                            <td style={{ fontWeight: 500 }}>Degraded Risk</td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", color: "var(--risk-medium)" }}>
                              {cmp.a.summary.degraded_risk_count}
                            </td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", color: "var(--risk-medium)" }}>
                              {cmp.b.summary.degraded_risk_count}
                            </td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontWeight: 600 }}>
                              {formatDelta(cmp.a.summary.degraded_risk_count, cmp.b.summary.degraded_risk_count)}
                            </td>
                            <td style={{ color: "var(--text-secondary)" }}>
                              {cmp.a.summary.degraded_risk_count === cmp.b.summary.degraded_risk_count
                                ? "Equal degraded exposure"
                                : `${cmp.a.summary.degraded_risk_count > cmp.b.summary.degraded_risk_count ? cmp.a.change_id : cmp.b.change_id} has higher degraded exposure`}
                            </td>
                          </tr>
                          <tr>
                            <td style={{ fontWeight: 500 }}>Uncertain Risk</td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)" }}>
                              {cmp.a.summary.uncertain_risk_count}
                            </td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)" }}>
                              {cmp.b.summary.uncertain_risk_count}
                            </td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontWeight: 600 }}>
                              {formatDelta(cmp.a.summary.uncertain_risk_count, cmp.b.summary.uncertain_risk_count)}
                            </td>
                            <td style={{ color: "var(--text-secondary)" }}>Unknown / inferred dependency edges</td>
                          </tr>
                          <tr>
                            <td style={{ fontWeight: 500 }}>Max Propagation Hops</td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)" }}>{cmp.a.summary.max_hops}</td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)" }}>{cmp.b.summary.max_hops}</td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontWeight: 600 }}>
                              {formatDelta(cmp.a.summary.max_hops, cmp.b.summary.max_hops, "h")}
                            </td>
                            <td style={{ color: "var(--text-secondary)" }}>{cmp.insights.depth_text}</td>
                          </tr>
                          <tr>
                            <td style={{ fontWeight: 500 }}>Affected Domains</td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)" }}>{cmp.a.affected_domains.length}</td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)" }}>{cmp.b.affected_domains.length}</td>
                            <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontWeight: 600 }}>
                              {formatDelta(cmp.a.affected_domains.length, cmp.b.affected_domains.length)}
                            </td>
                            <td style={{ color: "var(--text-secondary)" }}>
                              {cmp.insights.shared_domains.length} shared · {cmp.insights.only_a_domains.length} only {cmp.a.change_id} · {cmp.insights.only_b_domains.length} only {cmp.b.change_id}
                            </td>
                          </tr>
                        </tbody>
                      </table>
                    </div>

                    {/* Shared / Only A / Only B Domain Overlap Strip */}
                    <div
                      style={{
                        display: "grid",
                        gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))",
                        borderTop: "1px solid var(--border)",
                        fontSize: 12,
                      }}
                    >
                      <div style={{ padding: "10px 16px", borderRight: "1px solid var(--border)" }}>
                        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", textTransform: "uppercase" }}>
                          Shared Domains ({cmp.insights.shared_domains.length})
                        </div>
                        <div style={{ fontFamily: "var(--font-mono)", marginTop: 4, color: "var(--text-primary)" }}>
                          {cmp.insights.shared_domains.length > 0 ? cmp.insights.shared_domains.join(", ") : "None"}
                        </div>
                      </div>
                      <div style={{ padding: "10px 16px", borderRight: "1px solid var(--border)" }}>
                        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", textTransform: "uppercase" }}>
                          Only {cmp.a.change_id} ({cmp.insights.only_a_domains.length})
                        </div>
                        <div style={{ fontFamily: "var(--font-mono)", marginTop: 4, color: "var(--text-primary)" }}>
                          {cmp.insights.only_a_domains.length > 0 ? cmp.insights.only_a_domains.join(", ") : "None"}
                        </div>
                      </div>
                      <div style={{ padding: "10px 16px" }}>
                        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", textTransform: "uppercase" }}>
                          Only {cmp.b.change_id} ({cmp.insights.only_b_domains.length})
                        </div>
                        <div style={{ fontFamily: "var(--font-mono)", marginTop: 4, color: "var(--text-primary)" }}>
                          {cmp.insights.only_b_domains.length > 0 ? cmp.insights.only_b_domains.join(", ") : "None"}
                        </div>
                      </div>
                    </div>
                  </div>

                  {/* Synchronized Side-by-Side Detail */}
                  <div className="ps04-compare-grid">
                    <Ps04ComparisonColumn label="CHANGE A" side={cmp.a} />
                    <Ps04ComparisonColumn label="CHANGE B" side={cmp.b} />
                  </div>
                </>
              );
            })()}
          </div>
        )}

        {/* ── Simulation Analysis Workspace ── */}
        {mode !== "compare" && analysis && analysis.summary && (
          <>
            {/* Impact Brief Strip */}
            <div className="ps04-brief">
              <div style={{ display: "flex", flexDirection: "column", gap: 6, minWidth: 0 }}>
                {analysis.root_component && analysis.change && (
                  <>
                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                      <span style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                        {analysis.change.change_id} · {analysis.change.change_type}
                      </span>
                      <span style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                        {analysis.root_component.domain || "—"} · {analysis.root_component.component_type || "—"} ·{" "}
                        {analysis.root_component.criticality || "—"} · {analysis.root_component.version || "—"}
                      </span>
                    </div>
                    <div style={{ fontSize: 18, fontWeight: 600, fontFamily: "var(--font-mono)", color: "var(--text-primary)" }}>
                      {analysis.root_component.component_id} — {analysis.root_component.name}
                    </div>
                  </>
                )}
                <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center", marginTop: 2 }}>
                  <span className="risk-badge high" style={{ fontSize: 12, padding: "3px 9px" }}>
                    High: {analysis.summary.high_risk_count}
                  </span>
                  <span className="risk-badge medium" style={{ fontSize: 12, padding: "3px 9px" }}>
                    Degraded: {analysis.summary.degraded_risk_count}
                  </span>
                  <span className="risk-badge uncertain" style={{ fontSize: 12, padding: "3px 9px" }}>
                    Uncertain: {analysis.summary.uncertain_risk_count}
                  </span>
                </div>
              </div>

              <div className="ps04-brief-metrics">
                <div className="ps04-brief-metric">
                  <span className="ps04-brief-metric-val">{analysis.summary.total_exposed}</span>
                  <span className="ps04-brief-metric-lbl">
                    Exposed ({analysis.summary.direct_count} direct · {analysis.summary.indirect_count} indirect)
                  </span>
                </div>
                <div className="ps04-brief-metric">
                  <span className="ps04-brief-metric-val">{analysis.summary.max_hops}</span>
                  <span className="ps04-brief-metric-lbl">
                    Max {analysis.summary.max_hops === 1 ? "Hop" : "Hops"}
                  </span>
                </div>
              </div>
            </div>

            {/* Asymmetric Stage: Propagation Graph (~65%) + Right Rail (~35%) */}
            <div className="ps04-stage">
              <Ps04PropagationGraph
                analysis={analysis}
                selectedId={selectedCompId}
                onSelectNode={handleSelectComponentFromGraphOrPath}
              />

              <aside className="ps04-rail" aria-label="Critical path and domain blast radius">
                {/* Critical Path */}
                <div className="ps04-rail-section">
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
                    <span className="graph-header-label">Critical Path</span>
                    {analysis.critical_path && (
                      <span className={`risk-badge ${ps04RiskBadgeClass(analysis.critical_path.risk)}`}>
                        {analysis.critical_path.risk}
                      </span>
                    )}
                  </div>
                  {analysis.critical_path ? (
                    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                      <div style={{ fontFamily: "var(--font-mono)", fontSize: 12, color: "var(--text-primary)", fontWeight: 500 }}>
                        {analysis.critical_path.path.join(" → ")}
                      </div>
                      <div style={{ display: "flex", alignItems: "center", flexWrap: "wrap", gap: 5, fontSize: 12, color: "var(--text-secondary)" }}>
                        <span>Affects:</span>
                        {analysis.critical_path.affected_components.map((compId) => (
                          <button
                            key={compId}
                            type="button"
                            onClick={() => handleSelectComponentFromGraphOrPath(compId)}
                            style={{
                              border: "1px solid var(--border)",
                              background: selectedCompId === compId ? "var(--bg-nav-active)" : "var(--bg-subtle)",
                              borderRadius: "var(--radius-xs)",
                              padding: "2px 7px",
                              fontFamily: "var(--font-mono)",
                              fontSize: 12,
                              fontWeight: 500,
                              color: "var(--text-primary)",
                              cursor: "pointer",
                            }}
                            title={`Inspect ${compId}`}
                          >
                            {compId}
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : (
                    <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                      None — zero downstream dependents exposed.
                    </div>
                  )}
                </div>

                {/* Domain Blast Radius (All domains preserved, zero-impact muted) */}
                {domainSummary && domainSummary.rows.length > 0 && (() => {
                  const maxTotal = Math.max(1, ...domainSummary.rows.map((r) => r.total));
                  const sortedRows = [...domainSummary.rows].sort((a, b) => b.total - a.total);
                  return (
                    <div className="ps04-rail-section">
                      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
                        <span className="graph-header-label">Blast Radius by Domain</span>
                        <span style={{ fontSize: 11, fontFamily: "var(--font-mono)", color: "var(--text-dim)" }}>
                          {domainSummary.totals.total} total
                        </span>
                      </div>
                      <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                        {sortedRows.map((row) => {
                          const isActive = impactDomainFilter === row.domain;
                          const scalePct = (v: number) => `${(v / maxTotal) * 100}%`;
                          return (
                            <button
                              key={row.domain}
                              type="button"
                              className={`ps04-domain-row${isActive ? " active" : ""}`}
                              style={{ opacity: row.total === 0 && !isActive ? 0.58 : 1 }}
                              onClick={() => {
                                setImpactDomainFilter(isActive ? "ALL" : row.domain);
                                setActiveTab("impacts");
                              }}
                              title={`${row.domain}: ${row.high} High, ${row.degraded} Degraded, ${row.uncertain} Uncertain — click to filter table`}
                            >
                              <span
                                style={{
                                  fontFamily: "var(--font-mono)",
                                  fontSize: 12,
                                  fontWeight: isActive ? 600 : 500,
                                  color: "var(--text-primary)",
                                  whiteSpace: "nowrap",
                                  overflow: "hidden",
                                  textOverflow: "ellipsis",
                                }}
                              >
                                {row.domain}
                              </span>
                              <div
                                className="ps04-bar-track"
                                role="img"
                                aria-label={`${row.domain}: ${row.high} High, ${row.degraded} Degraded, ${row.uncertain} Uncertain`}
                              >
                                {row.high > 0 && <div className="ps04-bar-seg-high" style={{ width: scalePct(row.high) }} />}
                                {row.degraded > 0 && <div className="ps04-bar-seg-deg" style={{ width: scalePct(row.degraded) }} />}
                                {row.uncertain > 0 && <div className="ps04-bar-seg-unc" style={{ width: scalePct(row.uncertain) }} />}
                              </div>
                              <span
                                style={{
                                  fontFamily: "var(--font-mono)",
                                  fontSize: 11,
                                  color: "var(--text-secondary)",
                                  textAlign: "right",
                                  whiteSpace: "nowrap",
                                }}
                              >
                                <strong style={{ color: "var(--text-primary)" }}>{row.total}</strong>{" "}
                                ({row.high}/{row.degraded}/{row.uncertain})
                              </span>
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  );
                })()}
              </aside>
            </div>
          </>
        )}
      </div>

      {/* ── Lower Technical Tabs ── */}
      {mode !== "compare" && !analyzing && !analysisError && dataset && (
        <div className="results-tabs">
          <div className="tab-bar" role="tablist">
            <button
              className={`tab-btn${activeTab === "impacts" ? " active" : ""}`}
              onClick={() => setActiveTab("impacts")}
            >
              Impacted Components ({analysis?.exposures.length ?? 0})
            </button>
            <button
              className={`tab-btn${activeTab === "report" ? " active" : ""}`}
              onClick={() => setActiveTab("report")}
            >
              Impact Report
            </button>
            <button
              className={`tab-btn${activeTab === "rules" ? " active" : ""}`}
              onClick={() => setActiveTab("rules")}
            >
              Rules &amp; Limitations ({dataset.warnings.length} warnings)
            </button>
            <button
              className={`tab-btn${activeTab === "catalog" ? " active" : ""}`}
              onClick={() => setActiveTab("catalog")}
            >
              Component Catalog ({dataset.components.length})
            </button>
          </div>

          <div className="tab-panel">
            {/* 1. Impacted Components + Contextual Inspector */}
            {activeTab === "impacts" && (
              !analysis ? (
                <div className="empty-state">
                  <div className="empty-state-title">Select a scenario and click Run Simulation</div>
                </div>
              ) : (() => {
                const filteredExposures = analysis.exposures.filter((exp) => {
                  if (impactRiskFilter !== "ALL" && exp.risk !== impactRiskFilter) return false;
                  if (impactDomainFilter !== "ALL" && exp.domain !== impactDomainFilter) return false;
                  if (impactSearch.trim()) {
                    const q = impactSearch.toLowerCase();
                    return (
                      exp.component_id.toLowerCase().includes(q) ||
                      exp.component_name.toLowerCase().includes(q) ||
                      exp.domain.toLowerCase().includes(q) ||
                      exp.reason.toLowerCase().includes(q)
                    );
                  }
                  return true;
                });

                return (
                  <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                    {analysis.summary?.total_exposed === 0 && (
                      <div className="callout callout-info">
                        <CheckCircle size={16} style={{ flexShrink: 0 }} />
                        <span>
                          Zero downstream dependents exposed under R1–R2. Note: zero simulated exposure does not guarantee zero real-world operational risk.
                        </span>
                      </div>
                    )}

                    {/* Filter Toolbar */}
                    <div
                      style={{
                        display: "flex",
                        flexWrap: "wrap",
                        gap: 8,
                        alignItems: "center",
                      }}
                    >
                      <input
                        type="text"
                        className="details-input"
                        style={{ flex: "1 1 220px", height: 34, fontSize: 13 }}
                        placeholder="Filter by component ID, name, domain, or reason..."
                        value={impactSearch}
                        onChange={(e) => setImpactSearch(e.target.value)}
                        aria-label="Filter impacted components"
                      />
                      <select
                        className="details-input"
                        style={{ width: "auto", height: 34, fontSize: 13 }}
                        value={impactRiskFilter}
                        onChange={(e) => setImpactRiskFilter(e.target.value)}
                        aria-label="Filter by risk severity"
                      >
                        <option value="ALL">All Severities ({analysis.exposures.length})</option>
                        <option value="High">High</option>
                        <option value="Degraded">Degraded</option>
                        <option value="Uncertain">Uncertain</option>
                      </select>
                      {impactDomainFilter !== "ALL" && (
                        <button
                          type="button"
                          className="btn-secondary"
                          onClick={() => setImpactDomainFilter("ALL")}
                          title="Clear domain filter"
                        >
                          Domain: {impactDomainFilter} <X size={12} />
                        </button>
                      )}
                    </div>

                    {/* Full-width table by default; 60/40 split when a component is selected */}
                    <div className={`ps04-impacts-layout${selectedExposure ? " has-inspector" : ""}`}>
                      <div style={{ overflowX: "auto", border: "1px solid var(--border)", borderRadius: "var(--radius-sm)" }}>
                        <table className="impact-table">
                          <thead>
                            <tr>
                              <th>Component</th>
                              <th>Domain</th>
                              <th>Distance</th>
                              <th>Severity</th>
                              <th>Reason</th>
                            </tr>
                          </thead>
                          <tbody>
                            {filteredExposures.length === 0 ? (
                              <tr>
                                <td colSpan={5} style={{ textAlign: "center", padding: 20, color: "var(--text-dim)" }}>
                                  No components match the current filters.
                                </td>
                              </tr>
                            ) : (
                              filteredExposures.map((exp) => {
                                const isSelected = selectedCompId === exp.component_id;
                                return (
                                  <tr
                                    key={exp.component_id}
                                    onClick={() => setSelectedCompId(isSelected ? null : exp.component_id)}
                                    style={{
                                      cursor: "pointer",
                                      background: isSelected ? "var(--bg-nav-active)" : undefined,
                                    }}
                                  >
                                    <td>
                                      <div style={{ fontFamily: "var(--font-mono)", fontWeight: 600, fontSize: 12 }}>
                                        {exp.component_id}
                                      </div>
                                      <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                                        {exp.component_name}
                                      </div>
                                    </td>
                                    <td style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}>
                                      {exp.domain}
                                    </td>
                                    <td style={{ fontFamily: "var(--font-mono)", fontSize: 12, color: "var(--text-secondary)" }}>
                                      {exp.hops === 0 ? "ROOT" : exp.is_direct ? "Direct (1h)" : `Indirect (${exp.hops}h)`}
                                    </td>
                                    <td>
                                      <span className={`risk-badge ${ps04RiskBadgeClass(exp.risk)}`}>
                                        {exp.risk}
                                      </span>
                                    </td>
                                    <td style={{ fontSize: 12, color: "var(--text-secondary)", maxWidth: 360 }}>
                                      {exp.reason}
                                    </td>
                                  </tr>
                                );
                              })
                            )}
                          </tbody>
                        </table>
                      </div>

                      {/* Contextual Component Inspector */}
                      {selectedExposure && (
                        <aside className="ps04-inspector" aria-label="Selected component inspector">
                          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 8, borderBottom: "1px solid var(--border)", paddingBottom: 10 }}>
                            <div>
                              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                                <span style={{ fontFamily: "var(--font-mono)", fontWeight: 600, fontSize: 14 }}>
                                  {selectedExposure.component_id}
                                </span>
                                <span className={`risk-badge ${ps04RiskBadgeClass(selectedExposure.risk)}`}>
                                  {selectedExposure.risk}
                                </span>
                              </div>
                              <div style={{ fontSize: 13, color: "var(--text-secondary)", marginTop: 2 }}>
                                {selectedExposure.component_name} · {selectedExposure.domain} ·{" "}
                                {selectedExposure.hops === 0 ? "ROOT" : `${selectedExposure.hops} hop${selectedExposure.hops === 1 ? "" : "s"}`}
                              </div>
                            </div>
                            <button
                              type="button"
                              className="graph-ctrl-btn"
                              onClick={() => setSelectedCompId(null)}
                              aria-label="Close component inspector"
                              title="Close inspector"
                            >
                              <X size={13} />
                            </button>
                          </div>

                          <div style={{ fontSize: 13, color: "var(--text-primary)", lineHeight: 1.5 }}>
                            {selectedExposure.reason}
                          </div>

                          <div style={{ borderTop: "1px solid var(--border)", paddingTop: 10 }}>
                            <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", textTransform: "uppercase", marginBottom: 4 }}>
                              Recommendation
                            </div>
                            <div style={{ fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                              {selectedExposure.recommendation}
                            </div>
                          </div>

                          {selectedExposure.path_edges.length > 0 && (
                            <div style={{ borderTop: "1px solid var(--border)", paddingTop: 10 }}>
                              <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", textTransform: "uppercase", marginBottom: 6 }}>
                                Propagation Path &amp; Telemetry
                              </div>
                              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                                {selectedExposure.path_edges.map((pe) => (
                                  <div
                                    key={pe.dependency.edge_id}
                                    style={{
                                      padding: "8px 10px",
                                      background: "var(--bg-subtle)",
                                      border: "1px solid var(--border)",
                                      borderRadius: "var(--radius-sm)",
                                      fontFamily: "var(--font-mono)",
                                      fontSize: 11,
                                    }}
                                  >
                                    <div>
                                      [{pe.dependency.edge_id}] {pe.dependency.provider_id} →{" "}
                                      {pe.dependency.consumer_id} ({pe.dependency.contract_type || "Blank"} ·{" "}
                                      {pe.dependency.strength} · {pe.dependency.evidence || "Missing"})
                                    </div>
                                    <div style={{ color: "var(--text-dim)", marginTop: 3 }}>
                                      {pe.telemetry
                                        ? `Telemetry: ${pe.telemetry.observation_count} observation(s) (${pe.telemetry.first_timestamp} .. ${pe.telemetry.last_timestamp})`
                                        : "Telemetry: 0 observations matched"}
                                    </div>
                                  </div>
                                ))}
                              </div>
                            </div>
                          )}
                        </aside>
                      )}
                    </div>
                  </div>
                );
              })()
            )}

            {/* 2. Impact Report (Editorial Measure + Print Preserved) */}
            {activeTab === "report" && (() => {
              if (!analysis) {
                return (
                  <div className="empty-state">
                    <div className="empty-state-title">No Change Selected</div>
                    <div className="empty-state-sub">
                      Select a practice change or run a simulation above to view its one-page impact report.
                    </div>
                  </div>
                );
              }
              const report = buildPs04ImpactReport(analysis, dataset?.summary?.domains ?? []);
              return (
                <div
                  className="ps04-impact-report-printable"
                  style={{
                    maxWidth: 880,
                    margin: "0 auto",
                    padding: "18px 20px",
                    background: "var(--bg-surface)",
                    border: "1px solid var(--border)",
                    borderRadius: "var(--radius-md)",
                    display: "flex",
                    flexDirection: "column",
                    gap: 16,
                  }}
                >
                  {/* Report Header */}
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "flex-start",
                      gap: 12,
                      flexWrap: "wrap",
                      borderBottom: "1px solid var(--border)",
                      paddingBottom: 12,
                    }}
                  >
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-dim)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                        One-Page Change Impact Report · {report.change_id} · {report.change_type} ({report.urgency})
                      </div>
                      <div style={{ fontSize: 17, fontWeight: 600, fontFamily: "var(--font-mono)", marginTop: 2 }}>
                        {report.root_component
                          ? `${report.root_component.component_id} — ${report.root_component.name}`
                          : "Changed Component"}
                      </div>
                      {report.root_component && (
                        <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 2 }}>
                          Domain: {report.root_component.domain || "—"} · Type: {report.root_component.component_type || "—"} · Criticality: {report.root_component.criticality || "—"} · Version: {report.root_component.version || "—"}
                        </div>
                      )}
                      {report.description && (
                        <div style={{ fontSize: 13, color: "var(--text-secondary)", marginTop: 4 }}>
                          {report.description}
                        </div>
                      )}
                    </div>
                    <button
                      type="button"
                      className="btn-secondary ps04-no-print"
                      onClick={() => window.print()}
                    >
                      Print / Save PDF
                    </button>
                  </div>

                  {/* Overall Summary Strip */}
                  <div className="ps04-report-card" style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(150px, 1fr))", gap: 12, borderBottom: "1px solid var(--border)", paddingBottom: 12 }}>
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-dim)" }}>TOTAL EXPOSED</div>
                      <div style={{ fontSize: 18, fontWeight: 600, fontFamily: "var(--font-mono)" }}>
                        {report.summary.total_exposed}
                      </div>
                      <div style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                        {report.summary.direct_count} direct · {report.summary.indirect_count} indirect
                      </div>
                    </div>
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-dim)" }}>RISK BREAKDOWN</div>
                      <div style={{ fontSize: 12, fontFamily: "var(--font-mono)", marginTop: 4 }}>
                        {report.summary.high_risk_count} High · {report.summary.degraded_risk_count} Deg · {report.summary.uncertain_risk_count} Unc
                      </div>
                    </div>
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-dim)" }}>MAX DEPTH</div>
                      <div style={{ fontSize: 18, fontWeight: 600, fontFamily: "var(--font-mono)" }}>
                        {report.summary.max_hops} {report.summary.max_hops === 1 ? "hop" : "hops"}
                      </div>
                    </div>
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-dim)" }}>PATH EDGE EVIDENCE</div>
                      <div style={{ fontSize: 12, fontFamily: "var(--font-mono)", marginTop: 4 }}>
                        {report.evidence_counts.confirmed} Conf · {report.evidence_counts.observed} Obs · {report.evidence_counts.inferred} Inf · {report.evidence_counts.missing} Miss
                      </div>
                    </div>
                  </div>

                  {/* Impacted Domains & Critical Path */}
                  <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(260px, 1fr))", gap: 16 }}>
                    <div className="ps04-report-card" style={{ padding: "10px 12px", background: "var(--bg-subtle)", border: "1px solid var(--border)", borderRadius: "var(--radius-sm)" }}>
                      <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6 }}>
                        IMPACTED DOMAINS ({report.affected_domains.length})
                      </div>
                      {report.affected_domains.length === 0 ? (
                        <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                          No downstream domains exposed under R1–R2.
                        </div>
                      ) : (
                        <div style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12 }}>
                          {report.affected_domains.map((d) => (
                            <div key={d.domain} style={{ display: "flex", justifyContent: "space-between", fontFamily: "var(--font-mono)" }}>
                              <span>{d.domain}</span>
                              <span style={{ color: "var(--text-secondary)" }}>
                                {d.total} ({d.high}H / {d.degraded}D / {d.uncertain}U)
                              </span>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>

                    <div className="ps04-report-card" style={{ padding: "10px 12px", background: "var(--bg-subtle)", border: "1px solid var(--border)", borderRadius: "var(--radius-sm)" }}>
                      <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6 }}>
                        CRITICAL PATH
                      </div>
                      {report.critical_path ? (
                        <div style={{ fontSize: 12 }}>
                          <span className={`risk-badge ${ps04RiskBadgeClass(report.critical_path.risk)}`}>
                            {report.critical_path.risk}
                          </span>
                          <div style={{ fontFamily: "var(--font-mono)", marginTop: 6 }}>
                            {report.critical_path.path.join(" → ")}
                          </div>
                          <div style={{ fontSize: 11, color: "var(--text-secondary)", marginTop: 4 }}>
                            Affects: {report.critical_path.affected_components.join(", ")}
                          </div>
                        </div>
                      ) : (
                        <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                          None (zero downstream dependents).
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Representative Impact Paths */}
                  {report.representative_paths.length > 0 && (
                    <div>
                      <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6 }}>
                        REPRESENTATIVE IMPACT PATHS ({report.representative_paths.length}
                        {report.omitted_paths_count > 0 ? ` of ${report.summary.total_exposed}` : ""})
                      </div>
                      <div style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontFamily: "var(--font-mono)" }}>
                        {report.representative_paths.map((p) => (
                          <div
                            key={p.component_id}
                            style={{
                              padding: "6px 10px",
                              background: "var(--bg-subtle)",
                              border: "1px solid var(--border)",
                              borderRadius: "var(--radius-xs)",
                              display: "flex",
                              justifyContent: "space-between",
                              gap: 8,
                              flexWrap: "wrap",
                            }}
                          >
                            <span>
                              <strong>{p.component_id}</strong> ({p.domain}, {p.hops}h): {p.path.join(" → ")}
                            </span>
                            <span className={`risk-badge ${ps04RiskBadgeClass(p.risk)}`}>{p.risk}</span>
                          </div>
                        ))}
                        {report.omitted_paths_count > 0 && (
                          <div style={{ color: "var(--text-dim)", fontSize: 11 }}>
                            +{report.omitted_paths_count} additional exposed component(s) in Impacted Components tab.
                          </div>
                        )}
                      </div>
                    </div>
                  )}

                  {/* Pre-Change Recommendations */}
                  <div>
                    <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6 }}>
                      PRE-CHANGE TEST RECOMMENDATIONS ({report.recommendations.length}
                      {report.omitted_recommendations_count > 0 ? " shown" : ""})
                    </div>
                    <div style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12 }}>
                      {report.recommendations.map((rec) => (
                        <div
                          key={rec.component_id}
                          style={{
                            padding: "6px 10px",
                            background: "var(--bg-subtle)",
                            border: "1px solid var(--border)",
                            borderRadius: "var(--radius-xs)",
                          }}
                        >
                          <strong style={{ fontFamily: "var(--font-mono)" }}>{rec.component_id}</strong>{" "}
                          <span style={{ color: "var(--text-dim)" }}>({rec.risk}):</span>{" "}
                          <span style={{ color: "var(--text-secondary)" }}>{rec.recommendation}</span>
                        </div>
                      ))}
                      {report.omitted_recommendations_count > 0 && (
                        <div style={{ color: "var(--text-dim)", fontSize: 11 }}>
                          +{report.omitted_recommendations_count} additional recommendation(s) in Impacted Components tab.
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Evidence & Limitations */}
                  <div style={{ borderTop: "1px solid var(--border)", paddingTop: 10 }}>
                    <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6 }}>
                      EVIDENCE &amp; LIMITATIONS
                    </div>
                    <ul style={{ margin: 0, paddingLeft: 18, fontSize: 12, color: "var(--text-secondary)", display: "flex", flexDirection: "column", gap: 4 }}>
                      {report.limitations.map((lim, i) => (
                        <li key={i}>{lim}</li>
                      ))}
                    </ul>
                  </div>
                </div>
              );
            })()}

            {/* 3. Rules & Limitations (2-Column Editorial Split) */}
            {activeTab === "rules" && (
              <div className="ps04-rules-grid">
                <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
                  {analysis && analysis.limitations.length > 0 && (
                    <div>
                      <div style={{ fontSize: 11, fontWeight: 600, color: "var(--status-warn)", textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 8 }}>
                        Analysis Limitations &amp; Uncertainties
                      </div>
                      <ul style={{ paddingLeft: 18, fontSize: 13, color: "var(--text-secondary)", display: "flex", flexDirection: "column", gap: 6 }}>
                        {analysis.limitations.map((lim, i) => (
                          <li key={i}>{lim}</li>
                        ))}
                      </ul>
                    </div>
                  )}

                  <div>
                    <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-secondary)", textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 8 }}>
                      Official PS-04 Rules (R1–R6)
                    </div>
                    <div style={{ border: "1px solid var(--border)", borderRadius: "var(--radius-sm)", overflow: "hidden" }}>
                      {dataset.rules.map((r, i) => (
                        <div
                          key={r.rule}
                          style={{
                            padding: "10px 12px",
                            borderBottom: i < dataset.rules.length - 1 ? "1px solid var(--border)" : "none",
                            display: "flex",
                            alignItems: "flex-start",
                            gap: 10,
                            fontSize: 13,
                          }}
                        >
                          <span className="risk-badge low" style={{ flexShrink: 0 }}>{r.rule}</span>
                          <span style={{ color: "var(--text-secondary)" }}>{r.description}</span>
                        </div>
                      ))}
                    </div>
                  </div>
                </div>

                <div>
                  <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-secondary)", textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 8 }}>
                    Workbook Data Quality Warnings ({dataset.warnings.length})
                  </div>
                  <div style={{ border: "1px solid var(--border)", borderRadius: "var(--radius-sm)", overflow: "hidden" }}>
                    {dataset.warnings.map((w, i) => (
                      <div
                        key={i}
                        style={{
                          padding: "8px 12px",
                          borderBottom: i < dataset.warnings.length - 1 ? "1px solid var(--border)" : "none",
                          fontFamily: "var(--font-mono)",
                          fontSize: 12,
                          color: "var(--text-secondary)",
                        }}
                      >
                        <strong style={{ color: "var(--text-primary)" }}>[{w.kind}]</strong> {w.sheet} / {w.record_id}: {w.message}
                      </div>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {/* 4. Component Catalog */}
            {activeTab === "catalog" && (
              <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                  <button
                    className={`ps04-seg-btn${domainFilter === "ALL" ? " active" : ""}`}
                    style={{ border: "1px solid var(--border)" }}
                    onClick={() => setDomainFilter("ALL")}
                  >
                    All ({dataset.components.length})
                  </button>
                  {dataset.summary?.domains.map((dom) => (
                    <button
                      key={dom}
                      className={`ps04-seg-btn${domainFilter === dom ? " active" : ""}`}
                      style={{ border: "1px solid var(--border)" }}
                      onClick={() => setDomainFilter(dom)}
                    >
                      {dom}
                    </button>
                  ))}
                </div>

                <div style={{ overflowX: "auto", border: "1px solid var(--border)", borderRadius: "var(--radius-sm)" }}>
                  <table className="impact-table">
                    <thead>
                      <tr>
                        <th>ID</th>
                        <th>Name</th>
                        <th>Domain</th>
                        <th>Type</th>
                        <th>Criticality</th>
                        <th>Version</th>
                        <th></th>
                      </tr>
                    </thead>
                    <tbody>
                      {filteredComponents.map((c) => (
                        <tr key={c.component_id}>
                          <td style={{ fontFamily: "var(--font-mono)", fontWeight: 600 }}>{c.component_id}</td>
                          <td>{c.name}</td>
                          <td>{c.domain}</td>
                          <td>{c.component_type}</td>
                          <td>{c.criticality || "—"}</td>
                          <td style={{ fontFamily: "var(--font-mono)" }}>{c.version || "—"}</td>
                          <td>
                            <button
                              type="button"
                              className="btn-secondary"
                              onClick={() => handleSimulateComponent(c)}
                            >
                              Simulate
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
};

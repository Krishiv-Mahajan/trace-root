import React, { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckCircle,
  ChevronDown,
  ChevronRight,
  Database,
  GitBranch,
  Info,
  Play,
  RefreshCw,
  ShieldAlert,
} from "lucide-react";
import { analyzePs04Change, getPs04Dataset } from "../api/client";
import { summarizePs04BlastRadiusByDomain } from "./ps04Summary";
import { buildPs04ImpactReport } from "./ps04Report";
import {
  buildPs04Comparison,
  canCompareChanges,
  type Ps04ChangeSideSummary,
} from "./ps04Comparison";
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

function ps04RiskBadgeClass(risk: string): "high" | "medium" | "low" {
  switch (risk) {
    case "High":
      return "high";
    case "Degraded":
      return "medium";
    case "Uncertain":
    default:
      return "medium";
  }
}

function ps04RiskColor(risk: string): string {
  switch (risk) {
    case "High":
      return "#d65a5a";
    case "Degraded":
      return "#c99a42";
    default:
      return "#808080";
  }
}

// ── Layered SVG Propagation Graph ───────────────────────────────────────────

const Ps04PropagationGraph: React.FC<{
  analysis: Ps04AnalyzeResponse;
  selectedId: string | null;
  onSelectNode: (componentId: string) => void;
}> = ({ analysis, selectedId, onSelectNode }) => {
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
    const padX = 36;
    const padY = 36;
    const nodeW = 154;
    const nodeH = 44;

    const width = Math.max(640, padX * 2 + hopsList.length * colW);
    const height = Math.max(220, padY * 2 + maxPerCol * rowH);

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

    // Deduplicate directed edges across selected paths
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

  return (
    <div
      style={{
        background: "var(--bg-panel)",
        border: "1px solid var(--border)",
        marginBottom: 16,
        overflowX: "auto",
      }}
    >
      <div
        style={{
          padding: "8px 14px",
          borderBottom: "1px solid var(--border)",
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          fontSize: 11,
          color: "var(--text-secondary)",
          flexWrap: "wrap",
          gap: 8,
        }}
      >
        <span style={{ fontWeight: 600 }}>
          PROPAGATION GRAPH (provider → consumer, {analysis.exposures.length} nodes,{" "}
          {layout.edges.length} edges)
        </span>
        <div style={{ display: "flex", gap: 12, fontSize: 10 }}>
          <span style={{ color: "#d65a5a" }}>● High (Hard)</span>
          <span style={{ color: "#c99a42" }}>● Degraded (Soft)</span>
          <span style={{ color: "#909090" }}>┈ Uncertain (Unknown/Inferred)</span>
        </div>
      </div>

      <svg
        viewBox={`0 0 ${layout.width} ${layout.height}`}
        style={{ display: "block", width: "100%", height: "auto" }}
        role="img"
        aria-label="PS-04 dependency propagation graph"
      >
        <defs>
          <marker id="ps04-arrow-high" markerWidth="8" markerHeight="6" refX="7" refY="3" orient="auto">
            <polygon points="0 0, 8 3, 0 6" fill="#d65a5a" />
          </marker>
          <marker id="ps04-arrow-deg" markerWidth="8" markerHeight="6" refX="7" refY="3" orient="auto">
            <polygon points="0 0, 8 3, 0 6" fill="#c99a42" />
          </marker>
          <marker id="ps04-arrow-unc" markerWidth="8" markerHeight="6" refX="7" refY="3" orient="auto">
            <polygon points="0 0, 8 3, 0 6" fill="#707070" />
          </marker>
        </defs>

        {/* Edges */}
        {layout.edges.map((e) => {
          const fromPos = layout.pos.get(e.from);
          const toPos = layout.pos.get(e.to);
          if (!fromPos || !toPos) return null;
          const x1 = fromPos.x + layout.nodeW;
          const y1 = fromPos.y + layout.nodeH / 2;
          const x2 = toPos.x;
          const y2 = toPos.y + layout.nodeH / 2;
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
            <g key={e.edgeId}>
              <path
                d={`M ${x1} ${y1} C ${midX} ${y1}, ${midX} ${y2}, ${x2} ${y2}`}
                fill="none"
                stroke={color}
                strokeWidth={isCrit ? 2.4 : 1.5}
                strokeDasharray={e.isUncertain ? "4 3" : undefined}
                markerEnd={marker}
                opacity={0.9}
              />
              <rect
                x={midX - 42}
                y={midY - 14}
                width={84}
                height={13}
                rx={2}
                fill="#111111"
                opacity={0.85}
              />
              <text
                x={midX}
                y={midY - 5}
                textAnchor="middle"
                fill="var(--text-secondary)"
                fontSize={9}
                fontFamily="var(--font-mono)"
              >
                {e.label}
              </text>
            </g>
          );
        })}

        {/* Nodes */}
        {Array.from(layout.pos.values()).map(({ x, y, exp }) => {
          const isRoot = exp.hops === 0;
          const isSelected = selectedId === exp.component_id;
          const border = isSelected ? "#e8e8e8" : ps04RiskColor(exp.risk);

          return (
            <g
              key={exp.component_id}
              transform={`translate(${x}, ${y})`}
              onClick={() => onSelectNode(exp.component_id)}
              style={{ cursor: "pointer" }}
            >
              <rect
                width={layout.nodeW}
                height={layout.nodeH}
                rx={3}
                fill={isRoot ? "#1f1212" : "#151515"}
                stroke={border}
                strokeWidth={isSelected || isRoot ? 2 : 1.2}
              />
              <text
                x={10}
                y={17}
                fill="#e8e8e8"
                fontSize={11}
                fontWeight={600}
                fontFamily="var(--font-mono)"
              >
                {exp.component_id} {isRoot ? "(ROOT)" : `· H${exp.hops}`}
              </text>
              <text
                x={10}
                y={33}
                fill="#a0a0a0"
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
  );
};

// ── Side-by-Side Comparison Card ────────────────────────────────────────────

const Ps04ComparisonCard: React.FC<{
  label: string;
  accentColor: string;
  side: Ps04ChangeSideSummary;
}> = ({ label, accentColor, side }) => {
  const MAX_RECS = 6;
  const shownRecs = side.recommendations.slice(0, MAX_RECS);
  const extraRecs = Math.max(0, side.recommendations.length - shownRecs.length);

  return (
    <div
      style={{
        background: "var(--bg-panel)",
        border: "1px solid var(--border)",
        borderTop: `3px solid ${accentColor}`,
        padding: "14px 16px",
        display: "flex",
        flexDirection: "column",
        gap: 12,
      }}
    >
      {/* Header */}
      <div style={{ borderBottom: "1px solid var(--border)", paddingBottom: 10 }}>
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
              fontSize: 10,
              fontWeight: 700,
              fontFamily: "var(--font-mono)",
              color: accentColor,
              letterSpacing: "0.05em",
            }}
          >
            {label} · {side.change_id}
          </span>
          <span style={{ fontSize: 11, color: "var(--text-dim)", fontFamily: "var(--font-mono)" }}>
            {side.change_type} ({side.urgency})
          </span>
        </div>
        <div style={{ fontSize: 14, fontWeight: 700, fontFamily: "var(--font-mono)" }}>
          {side.root_component
            ? `${side.root_component.component_id} — ${side.root_component.name}`
            : "Changed Component"}
        </div>
        {side.root_component && (
          <div style={{ fontSize: 11, color: "var(--text-secondary)", marginTop: 2 }}>
            Domain: {side.root_component.domain || "—"} · Type: {side.root_component.component_type || "—"} · Criticality:{" "}
            {side.root_component.criticality || "—"}
          </div>
        )}
        {side.description && (
          <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 6 }}>
            {side.description}
          </div>
        )}
      </div>

      {/* Metrics Strip */}
      <div style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 8 }}>
        <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
          <div style={{ fontSize: 10, color: "var(--text-dim)" }}>TOTAL EXPOSED</div>
          <div style={{ fontSize: 18, fontWeight: 700, fontFamily: "var(--font-mono)" }}>
            {side.summary.total_exposed}
          </div>
          <div style={{ fontSize: 10, color: "var(--text-secondary)" }}>
            {side.summary.direct_count} direct · {side.summary.indirect_count} indirect
          </div>
        </div>
        <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
          <div style={{ fontSize: 10, color: "var(--text-dim)" }}>MAX DEPTH</div>
          <div style={{ fontSize: 18, fontWeight: 700, fontFamily: "var(--font-mono)" }}>
            {side.summary.max_hops} {side.summary.max_hops === 1 ? "hop" : "hops"}
          </div>
          <div style={{ fontSize: 10, color: "var(--text-secondary)" }}>
            {side.affected_domains.length} domain{side.affected_domains.length === 1 ? "" : "s"}
          </div>
        </div>
      </div>

      {/* Risk Breakdown */}
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <span className="risk-badge high">High: {side.summary.high_risk_count}</span>
        <span className="risk-badge medium">Degraded: {side.summary.degraded_risk_count}</span>
        <span className="risk-badge medium">Uncertain: {side.summary.uncertain_risk_count}</span>
      </div>

      {/* Affected Domains */}
      <div style={{ padding: "10px 12px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6 }}>
          AFFECTED DOMAINS ({side.affected_domains.length})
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

      {/* Critical Path */}
      <div style={{ padding: "10px 12px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6 }}>
          CRITICAL PATH
        </div>
        {side.critical_path ? (
          <div style={{ fontSize: 12 }}>
            <span className={`risk-badge ${ps04RiskBadgeClass(side.critical_path.risk)}`}>
              {side.critical_path.risk}
            </span>
            <div style={{ fontFamily: "var(--font-mono)", marginTop: 6 }}>
              {side.critical_path.path.join(" → ")}
            </div>
            <div style={{ fontSize: 11, color: "var(--text-secondary)", marginTop: 4 }}>
              Affects: {side.critical_path.affected_components.join(", ")}
            </div>
          </div>
        ) : (
          <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
            None (zero downstream dependents).
          </div>
        )}
      </div>

      {/* Recommendations */}
      <div>
        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6 }}>
          RECOMMENDATIONS ({side.recommendations.length})
        </div>
        {shownRecs.length === 0 ? (
          <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>No recommendations available.</div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 11 }}>
            {shownRecs.map((rec) => (
              <div
                key={rec.component_id}
                style={{
                  padding: "6px 8px",
                  background: "var(--bg-elevated)",
                  border: "1px solid var(--border)",
                }}
              >
                <strong style={{ fontFamily: "var(--font-mono)" }}>{rec.component_id}</strong>{" "}
                <span style={{ color: "var(--text-dim)" }}>({rec.risk}):</span>{" "}
                <span style={{ color: "var(--text-secondary)" }}>{rec.recommendation}</span>
              </div>
            ))}
            {extraRecs > 0 && (
              <div style={{ fontSize: 10, color: "var(--text-dim)" }}>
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
  const [compareError, setCompareError] = useState<string | null>(null);
  const [comparePair, setComparePair] = useState<{
    a: Ps04AnalyzeResponse;
    b: Ps04AnalyzeResponse;
  } | null>(null);

  const [analyzing, setAnalyzing] = useState(false);
  const [analysisError, setAnalysisError] = useState<string | null>(null);
  const [analysis, setAnalysis] = useState<Ps04AnalyzeResponse | null>(null);

  const [activeTab, setActiveTab] = useState<"impacts" | "report" | "rules" | "catalog">("impacts");
  const [expandedComp, setExpandedComp] = useState<string | null>(null);

  const loadDataset = async () => {
    setLoadingDataset(true);
    setDatasetError(null);
    try {
      const ds = await getPs04Dataset();
      setDataset(ds);
      if (ds.changes.length > 0 && !selectedChangeId) {
        setSelectedChangeId(ds.changes[0].change_id);
      }
      if (ds.changes.length > 0 && !compareChangeIdA) {
        setCompareChangeIdA(ds.changes[0].change_id);
      }
      if (ds.changes.length > 1 && !compareChangeIdB) {
        setCompareChangeIdB(ds.changes[1].change_id);
      } else if (ds.changes.length === 1 && !compareChangeIdB) {
        setCompareChangeIdB(ds.changes[0].change_id);
      }
      if (ds.components.length > 0 && !selectedComponentId) {
        setSelectedComponentId(ds.components[0].component_id);
      }
    } catch (err) {
      setDatasetError(err instanceof Error ? err.message : "Failed to load PS-04 workbook");
    } finally {
      setLoadingDataset(false);
    }
  };

  useEffect(() => {
    loadDataset();
  }, []);

  const runAnalysis = async (req: { change_id?: string; component_id?: string; change_type?: string }) => {
    setAnalyzing(true);
    setAnalysisError(null);
    setExpandedComp(null);
    try {
      const res = await analyzePs04Change(req);
      setAnalysis(res);
      setActiveTab("impacts");
    } catch (err) {
      setAnalysisError(err instanceof Error ? err.message : "PS-04 analysis failed");
      setAnalysis(null);
    } finally {
      setAnalyzing(false);
    }
  };

  const runComparison = async (idA: string, idB: string) => {
    if (!canCompareChanges(idA, idB)) return;
    setComparing(true);
    setCompareError(null);
    try {
      const [a, b] = await Promise.all([
        analyzePs04Change({ change_id: idA }),
        analyzePs04Change({ change_id: idB }),
      ]);
      setComparePair({ a, b });
    } catch (err) {
      setCompareError(err instanceof Error ? err.message : "PS-04 comparison failed");
      setComparePair(null);
    } finally {
      setComparing(false);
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

  return (
    <div className="investigate-page">
      <div className="ps04-no-print">
        <div className="page-section-label">INNOVEDAM 2026 · PS-04 Demo</div>
        <h1 className="page-heading">Before It Breaks — PS-04 Workbook Simulation</h1>
        <p className="page-subtitle">
          Official workbook-driven dependency impact analysis (R1–R6). Select one of the 36 practice changes or simulate any of the 60 components.
        </p>

      {/* Dataset Status Strip */}
      {loadingDataset ? (
        <div className="panel" style={{ padding: 16, marginBottom: 16, fontSize: 12 }}>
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
      ) : dataset?.summary ? (
        <div
          style={{
            padding: "8px 14px",
            background: "var(--bg-elevated)",
            border: "1px solid var(--border)",
            marginBottom: 16,
            display: "flex",
            flexWrap: "wrap",
            gap: 14,
            alignItems: "center",
            fontSize: 11,
            color: "var(--text-secondary)",
          }}
        >
          <span style={{ fontFamily: "var(--font-mono)", color: "var(--text-primary)", fontWeight: 600 }}>
            {dataset.workbook_path}
          </span>
          <span>{dataset.summary.component_count} Components</span>
          <span>{dataset.summary.domain_count} Domains</span>
          <span>{dataset.summary.dependency_count} Dependencies</span>
          <span>{dataset.summary.telemetry_count} Telemetry Rows</span>
          <span>{dataset.summary.change_count} Practice Changes</span>
          {dataset.summary.warnings_count > 0 && (
            <button
              type="button"
              onClick={() => setActiveTab("rules")}
              className="risk-badge medium"
              style={{ marginLeft: "auto", cursor: "pointer", border: "none" }}
            >
              {dataset.summary.warnings_count} Data Quality Warnings
            </button>
          )}
        </div>
      ) : null}

      {/* Scenario / Component Selector Form */}
      {dataset && (
        <form className="analysis-form" onSubmit={handleSubmit} style={{ marginBottom: 18 }}>
          <div className="form-section" style={{ gridColumn: "1 / -1" }}>
            <div style={{ display: "flex", gap: 8, marginBottom: 12, flexWrap: "wrap" }}>
              <button
                type="button"
                className={`tab-btn${mode === "practice" ? " active" : ""}`}
                onClick={() => setMode("practice")}
              >
                Practice Scenarios ({dataset.changes.length})
              </button>
              <button
                type="button"
                className={`tab-btn${mode === "adhoc" ? " active" : ""}`}
                onClick={() => setMode("adhoc")}
              >
                Explore Any Component ({dataset.components.length})
              </button>
              <button
                type="button"
                className={`tab-btn${mode === "compare" ? " active" : ""}`}
                onClick={() => setMode("compare")}
              >
                Compare Two Changes
              </button>
            </div>

            {mode === "practice" ? (
              <div style={{ display: "flex", gap: 12, flexWrap: "wrap", alignItems: "flex-end" }}>
                <div style={{ flex: "1 1 360px" }}>
                  <label className="form-section-label" htmlFor="ps04-change-select">
                    Select Practice Change
                  </label>
                  <select
                    id="ps04-change-select"
                    className="resource-search-input"
                    style={{ paddingLeft: 10 }}
                    value={selectedChangeId}
                    onChange={(e) => setSelectedChangeId(e.target.value)}
                  >
                    {dataset.changes.map((c) => (
                      <option key={c.change_id} value={c.change_id}>
                        {c.change_id} · {c.component_id} · {c.change_type} ({c.urgency})
                      </option>
                    ))}
                  </select>
                </div>
                <button type="submit" className="btn-primary" disabled={analyzing || !selectedChangeId}>
                  <Play size={13} /> {analyzing ? "Simulating…" : "Run PS-04 Simulation"}
                </button>
              </div>
            ) : mode === "adhoc" ? (
              <div style={{ display: "flex", gap: 12, flexWrap: "wrap", alignItems: "flex-end" }}>
                <div style={{ flex: "1 1 280px" }}>
                  <label className="form-section-label" htmlFor="ps04-comp-select">
                    Target Component
                  </label>
                  <select
                    id="ps04-comp-select"
                    className="resource-search-input"
                    style={{ paddingLeft: 10 }}
                    value={selectedComponentId}
                    onChange={(e) => setSelectedComponentId(e.target.value)}
                  >
                    {dataset.components.map((c) => (
                      <option key={c.component_id} value={c.component_id}>
                        {c.component_id} · {c.name} ({c.domain})
                      </option>
                    ))}
                  </select>
                </div>
                <div style={{ flex: "1 1 220px" }}>
                  <label className="form-section-label" htmlFor="ps04-type-select">
                    Change Type
                  </label>
                  <select
                    id="ps04-type-select"
                    className="resource-search-input"
                    style={{ paddingLeft: 10 }}
                    value={selectedChangeType}
                    onChange={(e) => setSelectedChangeType(e.target.value)}
                  >
                    {PS04_CHANGE_TYPES.map((ct) => (
                      <option key={ct} value={ct}>
                        {ct}
                      </option>
                    ))}
                  </select>
                </div>
                <button type="submit" className="btn-primary" disabled={analyzing || !selectedComponentId}>
                  <Play size={13} /> {analyzing ? "Simulating…" : "Run PS-04 Simulation"}
                </button>
              </div>
            ) : (
              <div>
                <div style={{ display: "flex", gap: 12, flexWrap: "wrap", alignItems: "flex-end" }}>
                  <div style={{ flex: "1 1 280px" }}>
                    <label className="form-section-label" htmlFor="ps04-compare-a">
                      Change A
                    </label>
                    <select
                      id="ps04-compare-a"
                      className="resource-search-input"
                      style={{ paddingLeft: 10 }}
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
                          {c.change_id} · {c.component_id} · {c.change_type} ({c.urgency})
                        </option>
                      ))}
                    </select>
                  </div>
                  <div style={{ flex: "1 1 280px" }}>
                    <label className="form-section-label" htmlFor="ps04-compare-b">
                      Change B
                    </label>
                    <select
                      id="ps04-compare-b"
                      className="resource-search-input"
                      style={{ paddingLeft: 10 }}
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
                          {c.change_id} · {c.component_id} · {c.change_type} ({c.urgency})
                        </option>
                      ))}
                    </select>
                  </div>
                  <button
                    type="submit"
                    className="btn-primary"
                    disabled={comparing || !canCompareChanges(compareChangeIdA, compareChangeIdB)}
                  >
                    <Play size={13} /> {comparing ? "Comparing…" : "Compare Changes"}
                  </button>
                </div>
                {compareChangeIdA && compareChangeIdA === compareChangeIdB && (
                  <div style={{ marginTop: 8, fontSize: 11, color: "#c99a42" }}>
                    Select two different practice changes to compare.
                  </div>
                )}
              </div>
            )}

            {mode === "practice" && selectedPracticeChange && (
              <div style={{ marginTop: 10, fontSize: 12, color: "var(--text-secondary)" }}>
                <strong>{selectedPracticeChange.change_id}:</strong> {selectedPracticeChange.description}
              </div>
            )}
          </div>
        </form>
      )}

      {mode !== "compare" && analysisError && (
        <div className="callout callout-danger" style={{ marginBottom: 16 }}>
          <ShieldAlert size={18} />
          <span>{analysisError}</span>
        </div>
      )}

      {/* Side-by-Side Comparison View */}
      {mode === "compare" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          {compareError && (
            <div className="callout callout-danger">
              <ShieldAlert size={18} />
              <span>{compareError}</span>
            </div>
          )}

          {comparing && (
            <div className="panel" style={{ padding: 16, fontSize: 12 }}>
              Running PS-04 impact analysis for {compareChangeIdA} and {compareChangeIdB}…
            </div>
          )}

          {!comparing && !compareError && !comparePair && (
            <div className="empty-state">
              <div className="empty-state-title">Select Two Practice Changes</div>
              <div className="empty-state-sub">
                Choose Change A and Change B above, then click Compare Changes to inspect their blast radius side-by-side.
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
                {/* Comparison Insights */}
                <div
                  style={{
                    background: "var(--bg-panel)",
                    border: "1px solid var(--border)",
                    padding: "14px 16px",
                    display: "flex",
                    flexDirection: "column",
                    gap: 10,
                  }}
                >
                  <div
                    style={{
                      fontSize: 11,
                      fontWeight: 600,
                      color: "var(--text-dim)",
                      textTransform: "uppercase",
                      letterSpacing: "0.04em",
                    }}
                  >
                    Comparison Insights ({cmp.a.change_id} vs {cmp.b.change_id})
                  </div>

                  {cmp.insights.both_zero_impact && (
                    <div className="callout callout-info" style={{ fontSize: 12 }}>
                      <Info size={16} />
                      <span>Both selected changes have zero downstream dependents under R1–R2.</span>
                    </div>
                  )}

                  <div
                    style={{
                      display: "grid",
                      gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))",
                      gap: 10,
                    }}
                  >
                    <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>EXPOSURE BREADTH</div>
                      <div style={{ fontSize: 12, marginTop: 4 }}>{cmp.insights.exposed_text}</div>
                    </div>
                    <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>HIGH-RISK SEVERITY</div>
                      <div style={{ fontSize: 12, marginTop: 4 }}>{cmp.insights.high_risk_text}</div>
                    </div>
                    <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>PROPAGATION DEPTH</div>
                      <div style={{ fontSize: 12, marginTop: 4 }}>{cmp.insights.depth_text}</div>
                    </div>
                  </div>

                  <div
                    style={{
                      display: "grid",
                      gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))",
                      gap: 10,
                      fontSize: 12,
                    }}
                  >
                    <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>
                        SHARED DOMAINS ({cmp.insights.shared_domains.length})
                      </div>
                      <div style={{ fontFamily: "var(--font-mono)", marginTop: 4 }}>
                        {cmp.insights.shared_domains.length > 0
                          ? cmp.insights.shared_domains.join(", ")
                          : "None"}
                      </div>
                    </div>
                    <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>
                        ONLY {cmp.a.change_id} ({cmp.insights.only_a_domains.length})
                      </div>
                      <div style={{ fontFamily: "var(--font-mono)", marginTop: 4 }}>
                        {cmp.insights.only_a_domains.length > 0
                          ? cmp.insights.only_a_domains.join(", ")
                          : "None"}
                      </div>
                    </div>
                    <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>
                        ONLY {cmp.b.change_id} ({cmp.insights.only_b_domains.length})
                      </div>
                      <div style={{ fontFamily: "var(--font-mono)", marginTop: 4 }}>
                        {cmp.insights.only_b_domains.length > 0
                          ? cmp.insights.only_b_domains.join(", ")
                          : "None"}
                      </div>
                    </div>
                  </div>
                </div>

                {/* Side-by-Side Cards */}
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "repeat(auto-fit, minmax(320px, 1fr))",
                    gap: 16,
                  }}
                >
                  <Ps04ComparisonCard label="CHANGE A" accentColor="#5b9bd5" side={cmp.a} />
                  <Ps04ComparisonCard label="CHANGE B" accentColor="#c99a42" side={cmp.b} />
                </div>
              </>
            );
          })()}
        </div>
      )}

      {/* Results Section */}
      {mode !== "compare" && analysis && analysis.summary && (
        <div>
          {/* Root Change Banner */}
          {analysis.root_component && analysis.change && (
            <div
              style={{
                padding: "12px 14px",
                background: "var(--bg-elevated)",
                border: "1px solid var(--border)",
                marginBottom: 14,
                display: "flex",
                flexWrap: "wrap",
                justifyContent: "space-between",
                alignItems: "center",
                gap: 10,
              }}
            >
              <div>
                <div style={{ fontSize: 11, color: "var(--text-dim)" }}>
                  SIMULATED CHANGE: {analysis.change.change_id} · {analysis.change.change_type}
                </div>
                <div style={{ fontSize: 15, fontWeight: 700, fontFamily: "var(--font-mono)" }}>
                  {analysis.root_component.component_id} — {analysis.root_component.name}
                </div>
                <div style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                  Domain: {analysis.root_component.domain || "—"} · Type:{" "}
                  {analysis.root_component.component_type || "—"} · Criticality:{" "}
                  {analysis.root_component.criticality || "—"} · Version:{" "}
                  {analysis.root_component.version || "—"}
                </div>
              </div>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <span className="risk-badge high">High: {analysis.summary.high_risk_count}</span>
                <span className="risk-badge medium">Degraded: {analysis.summary.degraded_risk_count}</span>
                <span className="risk-badge medium">Uncertain: {analysis.summary.uncertain_risk_count}</span>
              </div>
            </div>
          )}

          {/* KPI Summary Cards */}
          <div className="summary-grid" style={{ marginBottom: 16 }}>
            <div className="summary-stat">
              <GitBranch size={20} className="summary-stat-icon" />
              <div className="summary-stat-body">
                <div className="summary-stat-value">{analysis.summary.total_exposed}</div>
                <div className="summary-stat-label">Exposed Dependents</div>
              </div>
            </div>
            <div className="summary-stat">
              <AlertTriangle size={20} className="summary-stat-icon" />
              <div className="summary-stat-body">
                <div className="summary-stat-value">{analysis.summary.direct_count}</div>
                <div className="summary-stat-label">Direct Impacts (Hop 1)</div>
              </div>
            </div>
            <div className="summary-stat">
              <Database size={20} className="summary-stat-icon" />
              <div className="summary-stat-body">
                <div className="summary-stat-value">{analysis.summary.indirect_count}</div>
                <div className="summary-stat-label">Indirect Impacts (Hop 2+)</div>
              </div>
            </div>
            <div className="summary-stat">
              <Info size={20} className="summary-stat-icon" />
              <div className="summary-stat-body">
                <div className="summary-stat-value">{analysis.summary.max_hops}</div>
                <div className="summary-stat-label">Max Propagation Hops</div>
              </div>
            </div>
          </div>

          {/* Critical Path Callout */}
          {analysis.critical_path && (
            <div
              style={{
                padding: "10px 14px",
                background: "var(--risk-high-bg)",
                border: "1px solid var(--risk-high)",
                marginBottom: 16,
                fontSize: 12,
                display: "flex",
                flexWrap: "wrap",
                gap: 10,
                alignItems: "center",
              }}
            >
              <span className="risk-badge high">CRITICAL PATH ({analysis.critical_path.risk})</span>
              <span style={{ fontFamily: "var(--font-mono)" }}>
                {analysis.critical_path.path.join(" → ")}
              </span>
              <span style={{ color: "var(--text-secondary)", marginLeft: "auto", fontSize: 11 }}>
                Affects {analysis.critical_path.affected_components.join(", ")}
              </span>
            </div>
          )}

          {/* Blast-Radius Summary by Domain & Risk */}
          {(() => {
            const domainSummary = summarizePs04BlastRadiusByDomain(
              analysis.exposures,
              dataset?.summary?.domains ?? []
            );
            if (domainSummary.rows.length === 0) return null;
            return (
              <div
                style={{
                  marginBottom: 16,
                  border: "1px solid var(--border)",
                  background: "var(--bg-panel)",
                  overflowX: "auto",
                }}
              >
                <div
                  style={{
                    padding: "8px 12px",
                    borderBottom: "1px solid var(--border)",
                    fontSize: 11,
                    fontWeight: 600,
                    color: "var(--text-dim)",
                    textTransform: "uppercase",
                    letterSpacing: "0.04em",
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                  }}
                >
                  <span>Blast-Radius Summary by Domain &amp; Risk</span>
                  <span style={{ fontFamily: "var(--font-mono)", fontWeight: 400 }}>
                    Total Exposed: {domainSummary.totals.total}
                  </span>
                </div>
                <table className="impact-table">
                  <thead>
                    <tr>
                      <th>Domain</th>
                      <th style={{ textAlign: "right" }}>High</th>
                      <th style={{ textAlign: "right" }}>Degraded</th>
                      <th style={{ textAlign: "right" }}>Uncertain</th>
                      <th style={{ textAlign: "right" }}>Total</th>
                    </tr>
                  </thead>
                  <tbody>
                    {domainSummary.rows.map((row) => (
                      <tr key={row.domain} style={{ opacity: row.total === 0 ? 0.55 : 1 }}>
                        <td style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}>{row.domain}</td>
                        <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontSize: 12 }}>
                          {row.high}
                        </td>
                        <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontSize: 12 }}>
                          {row.degraded}
                        </td>
                        <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontSize: 12 }}>
                          {row.uncertain}
                        </td>
                        <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontSize: 12, fontWeight: 600 }}>
                          {row.total}
                        </td>
                      </tr>
                    ))}
                    <tr style={{ borderTop: "1px solid var(--border)", background: "var(--bg-elevated)", fontWeight: 700 }}>
                      <td style={{ fontSize: 12 }}>All Domains</td>
                      <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontSize: 12 }}>
                        {domainSummary.totals.high}
                      </td>
                      <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontSize: 12 }}>
                        {domainSummary.totals.degraded}
                      </td>
                      <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontSize: 12 }}>
                        {domainSummary.totals.uncertain}
                      </td>
                      <td style={{ textAlign: "right", fontFamily: "var(--font-mono)", fontSize: 12 }}>
                        {domainSummary.totals.total}
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
            );
          })()}

          {/* Interactive SVG Graph */}
          <Ps04PropagationGraph
            analysis={analysis}
            selectedId={expandedComp}
            onSelectNode={(id) => {
              setActiveTab("impacts");
              setExpandedComp(id);
            }}
          />
        </div>
      )}
      </div>

      {/* Tabs */}
      {mode !== "compare" && dataset && (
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
              Rules & Limitations ({dataset.warnings.length} warnings)
            </button>
            <button
              className={`tab-btn${activeTab === "catalog" ? " active" : ""}`}
              onClick={() => setActiveTab("catalog")}
            >
              Component Catalog ({dataset.components.length})
            </button>
          </div>

          <div className="tab-panel">
            {activeTab === "impacts" && (
              !analysis ? (
                <div className="empty-state">
                  <div className="empty-state-title">Select a scenario and click Run PS-04 Simulation</div>
                </div>
              ) : (
                <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                  {analysis.summary?.total_exposed === 0 && (
                    <div
                      className="callout callout-info"
                      style={{ display: "flex", alignItems: "center", gap: 8 }}
                    >
                      <CheckCircle size={16} style={{ flexShrink: 0 }} />
                      <span>
                        Zero downstream dependents exposed under R1–R2. Note: zero simulated exposure does not guarantee zero real-world operational risk.
                      </span>
                    </div>
                  )}

                  <div className="evidence-list">
                    {analysis.exposures.map((exp) => {
                      const isOpen = expandedComp === exp.component_id;
                      return (
                        <div
                          key={exp.component_id}
                          className="evidence-item"
                          style={{ flexDirection: "column", alignItems: "stretch", gap: 8 }}
                        >
                          <div
                            style={{
                              display: "flex",
                              alignItems: "center",
                              justifyContent: "space-between",
                              cursor: "pointer",
                              gap: 10,
                              flexWrap: "wrap",
                            }}
                            onClick={() => setExpandedComp(isOpen ? null : exp.component_id)}
                          >
                            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                              {isOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                              <span style={{ fontFamily: "var(--font-mono)", fontWeight: 600, fontSize: 12 }}>
                                {exp.component_id} · {exp.component_name}
                              </span>
                              <span style={{ fontSize: 10, color: "var(--text-dim)" }}>
                                {exp.domain} · {exp.hops === 0 ? "ROOT" : exp.is_direct ? "DIRECT (1 hop)" : `INDIRECT (${exp.hops} hops)`}
                              </span>
                            </div>
                            <span className={`risk-badge ${ps04RiskBadgeClass(exp.risk)}`}>
                              {exp.risk}
                            </span>
                          </div>

                          <div style={{ fontSize: 12, color: "var(--text-secondary)", paddingLeft: 21 }}>
                            {exp.reason}
                          </div>

                          {isOpen && (
                            <div
                              style={{
                                paddingLeft: 21,
                                borderLeft: "1px solid var(--border)",
                                display: "flex",
                                flexDirection: "column",
                                gap: 8,
                                fontSize: 11,
                              }}
                            >
                              <div>
                                <strong>Recommendation:</strong>{" "}
                                <span style={{ color: "var(--text-secondary)" }}>{exp.recommendation}</span>
                              </div>

                              {exp.path_edges.length > 0 && (
                                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                                  <strong>Propagation Path & Evidence:</strong>
                                  {exp.path_edges.map((pe) => (
                                    <div
                                      key={pe.dependency.edge_id}
                                      style={{
                                        padding: "6px 10px",
                                        background: "var(--bg-elevated)",
                                        border: "1px solid var(--border)",
                                        fontFamily: "var(--font-mono)",
                                        fontSize: 11,
                                      }}
                                    >
                                      <div>
                                        [{pe.dependency.edge_id}] {pe.dependency.provider_id} →{" "}
                                        {pe.dependency.consumer_id} ({pe.dependency.contract_type || "Blank"} ·{" "}
                                        Strength: {pe.dependency.strength} · Evidence:{" "}
                                        {pe.dependency.evidence || "Missing"})
                                      </div>
                                      <div style={{ color: "var(--text-dim)", fontSize: 10, marginTop: 2 }}>
                                        {pe.telemetry
                                          ? `Telemetry: ${pe.telemetry.observation_count} observation(s) (${pe.telemetry.first_timestamp} .. ${pe.telemetry.last_timestamp})`
                                          : "Telemetry: 0 observations matched to this edge"}
                                      </div>
                                    </div>
                                  ))}
                                </div>
                              )}
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
              )
            )}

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
                    padding: "16px 18px",
                    background: "var(--bg-panel)",
                    border: "1px solid var(--border)",
                    display: "flex",
                    flexDirection: "column",
                    gap: 14,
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
                      paddingBottom: 10,
                    }}
                  >
                    <div>
                      <div style={{ fontSize: 10, color: "var(--text-dim)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                        One-Page Change Impact Report · {report.change_id} · {report.change_type} ({report.urgency})
                      </div>
                      <div style={{ fontSize: 16, fontWeight: 700, fontFamily: "var(--font-mono)", marginTop: 2 }}>
                        {report.root_component
                          ? `${report.root_component.component_id} — ${report.root_component.name}`
                          : "Changed Component"}
                      </div>
                      {report.root_component && (
                        <div style={{ fontSize: 11, color: "var(--text-secondary)", marginTop: 2 }}>
                          Domain: {report.root_component.domain || "—"} · Type: {report.root_component.component_type || "—"} · Criticality: {report.root_component.criticality || "—"} · Version: {report.root_component.version || "—"}
                        </div>
                      )}
                      {report.description && (
                        <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 4 }}>
                          {report.description}
                        </div>
                      )}
                    </div>
                    <button
                      type="button"
                      className="tab-btn ps04-no-print"
                      onClick={() => window.print()}
                      style={{ border: "1px solid var(--border)", padding: "5px 10px", fontSize: 11 }}
                    >
                      Print / Save PDF
                    </button>
                  </div>

                  {/* Overall Summary Strip */}
                  <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(130px, 1fr))", gap: 8 }}>
                    <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>TOTAL EXPOSED</div>
                      <div style={{ fontSize: 18, fontWeight: 700, fontFamily: "var(--font-mono)" }}>
                        {report.summary.total_exposed}
                      </div>
                      <div style={{ fontSize: 10, color: "var(--text-secondary)" }}>
                        {report.summary.direct_count} direct · {report.summary.indirect_count} indirect
                      </div>
                    </div>
                    <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>RISK BREAKDOWN</div>
                      <div style={{ fontSize: 12, fontFamily: "var(--font-mono)", marginTop: 4 }}>
                        {report.summary.high_risk_count} High · {report.summary.degraded_risk_count} Deg · {report.summary.uncertain_risk_count} Unc
                      </div>
                    </div>
                    <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>MAX DEPTH</div>
                      <div style={{ fontSize: 18, fontWeight: 700, fontFamily: "var(--font-mono)" }}>
                        {report.summary.max_hops} {report.summary.max_hops === 1 ? "hop" : "hops"}
                      </div>
                    </div>
                    <div style={{ padding: "8px 10px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>PATH EDGE EVIDENCE</div>
                      <div style={{ fontSize: 11, fontFamily: "var(--font-mono)", marginTop: 4 }}>
                        {report.evidence_counts.confirmed} Conf · {report.evidence_counts.observed} Obs · {report.evidence_counts.inferred} Inf · {report.evidence_counts.missing} Miss
                      </div>
                    </div>
                  </div>

                  {/* Impacted Domains & Critical Path */}
                  <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(260px, 1fr))", gap: 12 }}>
                    <div style={{ padding: "10px 12px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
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

                    <div style={{ padding: "10px 12px", background: "var(--bg-elevated)", border: "1px solid var(--border)" }}>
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
                      <div style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 11, fontFamily: "var(--font-mono)" }}>
                        {report.representative_paths.map((p) => (
                          <div
                            key={p.component_id}
                            style={{
                              padding: "5px 8px",
                              background: "var(--bg-elevated)",
                              border: "1px solid var(--border)",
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
                          <div style={{ color: "var(--text-dim)", fontSize: 10 }}>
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
                      {report.omitted_recommendations_count > 0 ? ` shown` : ""})
                    </div>
                    <div style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 11 }}>
                      {report.recommendations.map((rec) => (
                        <div
                          key={rec.component_id}
                          style={{
                            padding: "6px 8px",
                            background: "var(--bg-elevated)",
                            border: "1px solid var(--border)",
                          }}
                        >
                          <strong style={{ fontFamily: "var(--font-mono)" }}>{rec.component_id}</strong>{" "}
                          <span style={{ color: "var(--text-dim)" }}>({rec.risk}):</span>{" "}
                          <span style={{ color: "var(--text-secondary)" }}>{rec.recommendation}</span>
                        </div>
                      ))}
                      {report.omitted_recommendations_count > 0 && (
                        <div style={{ color: "var(--text-dim)", fontSize: 10 }}>
                          +{report.omitted_recommendations_count} additional recommendation(s) in Impacted Components tab.
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Evidence & Limitations */}
                  <div>
                    <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-dim)", marginBottom: 6 }}>
                      EVIDENCE &amp; LIMITATIONS
                    </div>
                    <ul style={{ margin: 0, paddingLeft: 18, fontSize: 11, color: "var(--text-secondary)", display: "flex", flexDirection: "column", gap: 3 }}>
                      {report.limitations.map((lim, i) => (
                        <li key={i}>{lim}</li>
                      ))}
                    </ul>
                  </div>
                </div>
              );
            })()}

            {activeTab === "rules" && (
              <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
                {analysis && analysis.limitations.length > 0 && (
                  <div>
                    <div style={{ fontSize: 11, fontWeight: 600, color: "var(--status-warn)", marginBottom: 6 }}>
                      ANALYSIS LIMITATIONS & UNCERTAINTIES
                    </div>
                    <div className="evidence-list">
                      {analysis.limitations.map((lim, i) => (
                        <div key={i} className="evidence-item" style={{ fontSize: 12 }}>
                          {lim}
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                <div>
                  <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-secondary)", marginBottom: 6 }}>
                    OFFICIAL PS-04 RULES (R1–R6)
                  </div>
                  <div className="evidence-list">
                    {dataset.rules.map((r) => (
                      <div key={r.rule} className="evidence-item" style={{ gap: 10 }}>
                        <span className="risk-badge low" style={{ flexShrink: 0 }}>{r.rule}</span>
                        <span style={{ fontSize: 12, color: "var(--text-secondary)" }}>{r.description}</span>
                      </div>
                    ))}
                  </div>
                </div>

                <div>
                  <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-secondary)", marginBottom: 6 }}>
                    WORKBOOK DATA QUALITY WARNINGS ({dataset.warnings.length})
                  </div>
                  <div className="evidence-list">
                    {dataset.warnings.map((w, i) => (
                      <div key={i} className="evidence-item" style={{ justifyContent: "space-between", gap: 8 }}>
                        <span style={{ fontFamily: "var(--font-mono)", fontSize: 11 }}>
                          [{w.kind}] {w.sheet} / {w.record_id}: {w.message}
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {activeTab === "catalog" && (
              <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                  <button
                    className={`tab-btn${domainFilter === "ALL" ? " active" : ""}`}
                    onClick={() => setDomainFilter("ALL")}
                  >
                    All ({dataset.components.length})
                  </button>
                  {dataset.summary?.domains.map((dom) => (
                    <button
                      key={dom}
                      className={`tab-btn${domainFilter === dom ? " active" : ""}`}
                      onClick={() => setDomainFilter(dom)}
                    >
                      {dom}
                    </button>
                  ))}
                </div>

                <div style={{ overflowX: "auto" }}>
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

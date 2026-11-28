import React, { useState } from "react";
import {
  AlertTriangle,
  CheckCircle,
  ChevronDown,
  ChevronRight,
  Info,
  ShieldAlert,
  ShieldCheck,
  Wrench,
} from "lucide-react";
import type {
  AnalysisConfidence,
  AnalysisIntelligence,
  AssemblyWarning,
  BlastRadiusRisk,
  ConfidenceLevel,
  ImpactExplanation,
  OutputStatus,
  RecommendationPriority,
  RecommendationSet,
  ResourceIdentity,
  RiskLevel,
} from "../types";
import { parseProviderID } from "../utils/resource";
import { groupRecommendationsByCategory } from "./investigationHelpers";

// ── Pure Formatting & Mapping Helpers ───────────────────────────────────────

export function getRiskBadgeClass(level: RiskLevel): "high" | "medium" | "low" {
  switch (level) {
    case "CRITICAL":
    case "HIGH":
      return "high";
    case "MEDIUM":
      return "medium";
    case "LOW":
      return "low";
    default:
      return "medium";
  }
}

export function getConfidenceBadgeClass(level: ConfidenceLevel): "high" | "medium" | "low" {
  switch (level) {
    case "HIGH":
      return "low"; // green (--risk-low / --status-ok)
    case "MEDIUM":
      return "medium"; // amber
    case "LOW":
      return "high"; // red (--risk-high / --status-error)
    default:
      return "medium";
  }
}

export function getPriorityBadgeClass(priority: RecommendationPriority): "high" | "medium" | "low" {
  switch (priority) {
    case "CRITICAL":
    case "HIGH":
      return "high";
    case "MEDIUM":
      return "medium";
    case "LOW":
      return "low";
    default:
      return "medium";
  }
}

export function formatConfidenceDelta(delta: number): string {
  if (delta > 0) return `+${delta}`;
  return `${delta}`;
}

export function formatStatusLabel(status: OutputStatus): string {
  switch (status) {
    case "COMPLETE":
      return "Analysis Complete";
    case "PARTIAL":
      return "Analysis Partial";
    case "DEGRADED":
      return "Analysis Degraded";
    case "UNSPECIFIED":
      return "Status Unspecified";
    default:
      return `Status: ${status}`;
  }
}

// ── Assembly Warnings Banner ────────────────────────────────────────────────

export const AssemblyWarningsBanner: React.FC<{ warnings?: AssemblyWarning[] }> = ({ warnings }) => {
  if (!warnings || warnings.length === 0) return null;

  return (
    <div
      style={{
        background: "var(--status-warn-bg)",
        border: "1px solid var(--status-warn-border)",
        borderRadius: "var(--radius-sm)",
        color: "var(--status-warn)",
        padding: "10px 14px",
        marginBottom: 16,
        fontSize: 12,
        display: "flex",
        flexDirection: "column",
        gap: 6,
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 600 }}>
        <AlertTriangle size={15} style={{ flexShrink: 0, color: "var(--status-warn)" }} />
        <span>Assembly Consistency Warnings ({warnings.length})</span>
      </div>
      {warnings.map((w, idx) => (
        <div key={idx} style={{ fontSize: 11, color: "var(--text-secondary)", paddingLeft: 23 }}>
          <span style={{ fontFamily: "var(--font-mono)", color: "var(--text-primary)", marginRight: 6 }}>
            [{w.code}]
          </span>
          {w.message}
        </div>
      ))}
    </div>
  );
};

// ── Intelligence Overview Cards (Risk vs Confidence) ────────────────────────

export const IntelligenceOverviewCards: React.FC<{
  intelligence: AnalysisIntelligence;
  onSelectTab?: (tab: "risk" | "confidence" | "recommendations") => void;
}> = ({ intelligence, onSelectTab }) => {
  const risk = intelligence.risk;
  const confidence = intelligence.confidence;
  const recCount = intelligence.recommendations?.recommendations.length ?? 0;

  if (!risk && !confidence) return null;

  return (
    <div
      style={{
        display: "grid",
        gridTemplateColumns: "repeat(auto-fit, minmax(260px, 1fr))",
        gap: 12,
        marginBottom: 16,
      }}
    >
      {risk && (
        <div
          className="summary-stat"
          onClick={() => onSelectTab?.("risk")}
          style={{
            cursor: onSelectTab ? "pointer" : "default",
            borderLeft: `3px solid var(--risk-${getRiskBadgeClass(risk.level)})`,
          }}
        >
          <ShieldAlert
            size={20}
            className="summary-stat-icon"
            style={{ color: `var(--risk-${getRiskBadgeClass(risk.level)})` }}
          />
          <div className="summary-stat-body" style={{ width: "100%" }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
              <div className="summary-stat-value">
                {risk.score}
                <span style={{ fontSize: 11, color: "var(--text-dim)", fontWeight: 400 }}>/100</span>
              </div>
              <span className={`risk-badge ${getRiskBadgeClass(risk.level)}`}>{risk.level}</span>
            </div>
            <div className="summary-stat-label">Change Risk Score</div>
            <div style={{ fontSize: 10, color: "var(--text-dim)", marginTop: 2 }}>
              Structural exposure · {risk.components.length} component{risk.components.length === 1 ? "" : "s"}
            </div>
          </div>
        </div>
      )}

      {confidence && (
        <div
          className="summary-stat"
          onClick={() => onSelectTab?.("confidence")}
          style={{
            cursor: onSelectTab ? "pointer" : "default",
            borderLeft: `3px solid var(--risk-${getConfidenceBadgeClass(confidence.level)})`,
          }}
        >
          <ShieldCheck
            size={20}
            className="summary-stat-icon"
            style={{ color: `var(--risk-${getConfidenceBadgeClass(confidence.level)})` }}
          />
          <div className="summary-stat-body" style={{ width: "100%" }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
              <div className="summary-stat-value">
                {confidence.score}
                <span style={{ fontSize: 11, color: "var(--text-dim)", fontWeight: 400 }}>/100</span>
              </div>
              <span className={`risk-badge ${getConfidenceBadgeClass(confidence.level)}`}>
                {confidence.level}
              </span>
            </div>
            <div className="summary-stat-label">Evidence Confidence</div>
            <div style={{ fontSize: 10, color: "var(--text-dim)", marginTop: 2 }}>
              Evidential support · {recCount} recommendation{recCount === 1 ? "" : "s"}
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

// ── A. Risk Assessment Panel ────────────────────────────────────────────────

export const RiskPanel: React.FC<{
  risk?: BlastRadiusRisk | null;
  onSelectResource?: (res: ResourceIdentity) => void;
}> = ({ risk, onSelectResource }) => {
  const [expandedIdx, setExpandedIdx] = useState<number | null>(null);

  if (!risk) {
    return (
      <div className="empty-state">
        <div className="empty-state-title">Risk assessment unavailable</div>
        <div className="empty-state-sub">No risk scoring data was returned for this analysis.</div>
      </div>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* Overall Risk Header */}
      <div
        style={{
          padding: "12px 14px",
          background: "var(--bg-elevated)",
          border: "1px solid var(--border)",
          display: "flex",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 12,
        }}
      >
        <div>
          <div style={{ fontSize: 11, color: "var(--text-dim)", textTransform: "uppercase", letterSpacing: "0.04em" }}>
            Overall Blast-Radius Risk
          </div>
          <div style={{ display: "flex", alignItems: "baseline", gap: 10, marginTop: 4 }}>
            <span style={{ fontSize: 22, fontWeight: 700, fontFamily: "var(--font-mono)" }}>
              {risk.score}/100
            </span>
            <span className={`risk-badge ${getRiskBadgeClass(risk.level)}`}>{risk.level}</span>
          </div>
        </div>
        <div style={{ fontSize: 11, color: "var(--text-secondary)", maxWidth: 420 }}>
          Measures structural exposure based on hop depth, change semantics, path redundancy, and completeness.
          Distinct from evidential confidence.
        </div>
      </div>

      {/* Summary Risk Factors */}
      {risk.summary_factors.length > 0 && (
        <div>
          <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-secondary)", marginBottom: 8, textTransform: "uppercase" }}>
            Risk Drivers ({risk.summary_factors.length})
          </div>
          <div className="evidence-list">
            {risk.summary_factors.map((f, i) => (
              <div key={i} className="evidence-item" style={{ justifyContent: "space-between", gap: 12 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                  <span style={{ fontFamily: "var(--font-mono)", fontSize: 11, fontWeight: 600, color: "var(--text-primary)" }}>
                    {f.rule_id}
                  </span>
                  <span style={{ fontSize: 12, color: "var(--text-secondary)" }}>{f.description}</span>
                </div>
                <span className="risk-badge medium" style={{ flexShrink: 0 }}>
                  +{f.points} pts
                </span>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Per-Component Risk Breakdown */}
      <div>
        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-secondary)", marginBottom: 8, textTransform: "uppercase" }}>
          Component Risk Breakdown ({risk.components.length})
        </div>
        {risk.components.length === 0 ? (
          <div className="empty-state" style={{ padding: "20px 12px" }}>
            <div className="empty-state-title">No impacted components scored</div>
          </div>
        ) : (
          <div className="evidence-list">
            {risk.components.map((comp, idx) => {
              const parsed = parseProviderID(comp.resource.provider_id);
              const isOpen = expandedIdx === idx;
              return (
                <div
                  key={idx}
                  className="evidence-item"
                  style={{ flexDirection: "column", alignItems: "stretch", gap: 8 }}
                >
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 10,
                      cursor: "pointer",
                      flexWrap: "wrap",
                    }}
                    onClick={() => setExpandedIdx(isOpen ? null : idx)}
                  >
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      {isOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                      <span
                        style={{
                          fontFamily: "var(--font-mono)",
                          fontSize: 12,
                          fontWeight: 600,
                          textDecoration: onSelectResource ? "underline" : "none",
                        }}
                        onClick={(e) => {
                          if (onSelectResource) {
                            e.stopPropagation();
                            onSelectResource(comp.resource);
                          }
                        }}
                        title={comp.resource.provider_id}
                      >
                        {parsed.name}
                      </span>
                      <span style={{ fontSize: 10, color: "var(--text-dim)" }}>
                        {comp.resource.resource_type} · {comp.impact_type} (depth {comp.depth})
                      </span>
                    </div>
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <span style={{ fontFamily: "var(--font-mono)", fontSize: 11 }}>{comp.score}/100</span>
                      <span className={`risk-badge ${getRiskBadgeClass(comp.level)}`}>{comp.level}</span>
                    </div>
                  </div>
                  {isOpen && comp.factors.length > 0 && (
                    <div
                      style={{
                        paddingLeft: 20,
                        borderLeft: "1px solid var(--border)",
                        display: "flex",
                        flexDirection: "column",
                        gap: 4,
                      }}
                    >
                      {comp.factors.map((cf, j) => (
                        <div key={j} style={{ display: "flex", justifyContent: "space-between", fontSize: 11, gap: 8 }}>
                          <span style={{ color: "var(--text-secondary)" }}>
                            <strong style={{ fontFamily: "var(--font-mono)", color: "var(--text-primary)" }}>
                              {cf.rule_id}
                            </strong>{" "}
                            — {cf.description}
                          </span>
                          <span style={{ fontFamily: "var(--font-mono)", color: "var(--text-dim)", flexShrink: 0 }}>
                            +{cf.points}
                          </span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
};

// ── B. Confidence & Evidence Quality Panel ──────────────────────────────────

export const ConfidencePanel: React.FC<{
  confidence?: AnalysisConfidence | null;
  explanation?: ImpactExplanation | null;
}> = ({ confidence, explanation }) => {
  if (!confidence) {
    return (
      <div className="empty-state">
        <div className="empty-state-title">Confidence assessment unavailable</div>
        <div className="empty-state-sub">No confidence scoring data was returned for this analysis.</div>
      </div>
    );
  }

  const evidenceRefs = explanation?.supporting_evidence ?? [];
  const resolvedCount = evidenceRefs.filter((e) => e.resolved).length;
  const unresolvedCount = evidenceRefs.filter((e) => !e.resolved).length;
  const uncertainties = explanation?.uncertainties_and_limitations ?? [];

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* Header */}
      <div
        style={{
          padding: "12px 14px",
          background: "var(--bg-elevated)",
          border: "1px solid var(--border)",
          display: "flex",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 12,
        }}
      >
        <div>
          <div style={{ fontSize: 11, color: "var(--text-dim)", textTransform: "uppercase", letterSpacing: "0.04em" }}>
            Evidential Confidence
          </div>
          <div style={{ display: "flex", alignItems: "baseline", gap: 10, marginTop: 4 }}>
            <span style={{ fontSize: 22, fontWeight: 700, fontFamily: "var(--font-mono)" }}>
              {confidence.score}/100
            </span>
            <span className={`risk-badge ${getConfidenceBadgeClass(confidence.level)}`}>
              {confidence.level}
            </span>
          </div>
        </div>
        <div style={{ fontSize: 12, color: "var(--text-secondary)", maxWidth: 460 }}>
          {confidence.summary}
        </div>
      </div>

      {/* Evidence Coverage Strip */}
      {evidenceRefs.length > 0 && (
        <div style={{ display: "flex", gap: 12, flexWrap: "wrap", fontSize: 11 }}>
          <span className="risk-badge low">
            {resolvedCount} Resolved Evidence Ref{resolvedCount === 1 ? "" : "s"}
          </span>
          {unresolvedCount > 0 && (
            <span className="risk-badge high">
              {unresolvedCount} Unresolved / Missing Evidence Ref{unresolvedCount === 1 ? "" : "s"}
            </span>
          )}
        </div>
      )}

      {/* Confidence Factors */}
      <div>
        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-secondary)", marginBottom: 8, textTransform: "uppercase" }}>
          Supporting & Limiting Factors ({confidence.factors.length})
        </div>
        <div className="evidence-list">
          {confidence.factors.map((f, i) => {
            const isPenalty = f.delta < 0;
            const isNeutral = f.delta === 0;
            return (
              <div key={i} className="evidence-item" style={{ justifyContent: "space-between", gap: 12 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                  <span style={{ fontFamily: "var(--font-mono)", fontSize: 11, fontWeight: 600 }}>
                    {f.rule_id}
                  </span>
                  <span style={{ fontSize: 12, color: "var(--text-secondary)" }}>{f.description}</span>
                </div>
                <span
                  className={`risk-badge ${isPenalty ? "high" : isNeutral ? "medium" : "low"}`}
                  style={{ flexShrink: 0 }}
                >
                  {formatConfidenceDelta(f.delta)} pts
                </span>
              </div>
            );
          })}
        </div>
      </div>

      {/* Uncertainties & Limitations */}
      {uncertainties.length > 0 && (
        <div>
          <div style={{ fontSize: 11, fontWeight: 600, color: "var(--status-warn)", marginBottom: 8, textTransform: "uppercase" }}>
            Uncertainties & Limitations ({uncertainties.length})
          </div>
          <div className="evidence-list">
            {uncertainties.map((u, i) => (
              <div
                key={i}
                className="evidence-item"
                style={{ flexDirection: "column", alignItems: "flex-start", gap: 4 }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <span className="risk-badge medium" style={{ fontSize: 9 }}>{u.source}</span>
                  <span style={{ fontFamily: "var(--font-mono)", fontSize: 11, fontWeight: 600 }}>
                    {u.rule_id}
                  </span>
                </div>
                <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>{u.message}</div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};

// ── C. Impact Explanation Panel ─────────────────────────────────────────────

export const ExplanationPanel: React.FC<{
  explanation?: ImpactExplanation | null;
  onSelectResource?: (res: ResourceIdentity) => void;
}> = ({ explanation, onSelectResource }) => {
  const [expandedComp, setExpandedComp] = useState<number | null>(null);

  if (!explanation) {
    return (
      <div className="empty-state">
        <div className="empty-state-title">Structured explanation unavailable</div>
        <div className="empty-state-sub">No explanation payload was returned for this analysis.</div>
      </div>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* Overall Summary */}
      <div
        style={{
          padding: "12px 14px",
          background: "var(--bg-elevated)",
          border: "1px solid var(--border)",
          display: "flex",
          flexDirection: "column",
          gap: 6,
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <Info size={14} style={{ color: "var(--text-secondary)" }} />
          <span style={{ fontSize: 11, fontWeight: 600, textTransform: "uppercase", color: "var(--text-secondary)" }}>
            Impact Explanation Summary
          </span>
          {explanation.change_type && (
            <span className="risk-badge medium" style={{ fontSize: 9, marginLeft: "auto" }}>
              {explanation.change_type}
            </span>
          )}
        </div>
        <div style={{ fontSize: 12, color: "var(--text-primary)", lineHeight: 1.5 }}>
          {explanation.overall_summary}
        </div>
      </div>

      {/* Component Explanations */}
      <div>
        <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-secondary)", marginBottom: 8, textTransform: "uppercase" }}>
          Why Components Are Impacted ({explanation.components.length})
        </div>
        {explanation.components.length === 0 ? (
          <div className="empty-state" style={{ padding: "20px 12px" }}>
            <CheckCircle size={20} style={{ color: "var(--status-ok)" }} />
            <div className="empty-state-title">No impacted components to explain</div>
          </div>
        ) : (
          <div className="evidence-list">
            {explanation.components.map((comp, idx) => {
              const parsed = parseProviderID(comp.resource.provider_id);
              const isOpen = expandedComp === idx;
              return (
                <div
                  key={idx}
                  className="evidence-item"
                  style={{ flexDirection: "column", alignItems: "stretch", gap: 8 }}
                >
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      cursor: "pointer",
                      gap: 8,
                      flexWrap: "wrap",
                    }}
                    onClick={() => setExpandedComp(isOpen ? null : idx)}
                  >
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      {isOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                      <span
                        style={{
                          fontFamily: "var(--font-mono)",
                          fontSize: 12,
                          fontWeight: 600,
                          textDecoration: onSelectResource ? "underline" : "none",
                        }}
                        onClick={(e) => {
                          if (onSelectResource) {
                            e.stopPropagation();
                            onSelectResource(comp.resource);
                          }
                        }}
                      >
                        {parsed.name}
                      </span>
                      <span className={`risk-badge ${comp.depth === 1 ? "high" : "medium"}`} style={{ fontSize: 9 }}>
                        {comp.impact_type} · {comp.depth} {comp.depth === 1 ? "HOP" : "HOPS"}
                      </span>
                    </div>
                    <span style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                      {comp.reasons.length} reason{comp.reasons.length === 1 ? "" : "s"} · {comp.paths.length} path
                      {comp.paths.length === 1 ? "" : "s"}
                    </span>
                  </div>

                  <div style={{ fontSize: 12, color: "var(--text-secondary)", paddingLeft: 21 }}>
                    {comp.summary}
                  </div>

                  {isOpen && (
                    <div
                      style={{
                        paddingLeft: 21,
                        borderLeft: "1px solid var(--border)",
                        display: "flex",
                        flexDirection: "column",
                        gap: 8,
                      }}
                    >
                      {comp.reasons.map((r, rIdx) => (
                        <div key={rIdx} style={{ fontSize: 11, display: "flex", gap: 8, alignItems: "baseline" }}>
                          <span className="risk-badge low" style={{ fontSize: 9, flexShrink: 0 }}>
                            {r.category}
                          </span>
                          <span style={{ color: "var(--text-secondary)" }}>
                            <strong style={{ fontFamily: "var(--font-mono)", color: "var(--text-primary)" }}>
                              {r.rule_id}
                            </strong>
                            : {r.text}
                          </span>
                        </div>
                      ))}

                      {comp.paths.length > 0 && (
                        <div style={{ marginTop: 4 }}>
                          <div style={{ fontSize: 10, color: "var(--text-dim)", marginBottom: 4 }}>
                            PROPAGATION CHAINS:
                          </div>
                          {comp.paths.map((p, pIdx) => (
                            <div key={pIdx} style={{ fontSize: 11, fontFamily: "var(--font-mono)", color: "var(--text-secondary)", marginBottom: 2 }}>
                              • {p.chain.map((node) => parseProviderID(node.provider_id).name).join(" → ")}
                            </div>
                          ))}
                        </div>
                      )}

                      {comp.evidence_references.length > 0 && (
                        <div style={{ fontSize: 10, color: "var(--text-dim)" }}>
                          Evidence IDs:{" "}
                          {comp.evidence_references
                            .map((e) => `${e.id.slice(0, 8)}${e.resolved ? "" : " (unresolved)"}`)
                            .join(", ")}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
};

// ── D. Engineering Recommendations Panel ────────────────────────────────────

export const RecommendationsPanel: React.FC<{
  recommendations?: RecommendationSet | null;
  onSelectResource?: (res: ResourceIdentity) => void;
}> = ({ recommendations, onSelectResource }) => {
  if (!recommendations) {
    return (
      <div className="empty-state">
        <div className="empty-state-title">Recommendations unavailable</div>
        <div className="empty-state-sub">No engineering recommendations were returned for this analysis.</div>
      </div>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      <div
        style={{
          padding: "10px 14px",
          background: "var(--bg-elevated)",
          border: "1px solid var(--border)",
          fontSize: 12,
          color: "var(--text-secondary)",
          display: "flex",
          alignItems: "center",
          gap: 8,
        }}
      >
        <Wrench size={14} style={{ flexShrink: 0 }} />
        <span>{recommendations.summary}</span>
      </div>

      {recommendations.recommendations.length === 0 ? (
        <div className="empty-state">
          <CheckCircle size={24} style={{ color: "var(--status-ok)" }} />
          <div className="empty-state-title">No special mitigations required</div>
          <div className="empty-state-sub">Standard pre-change checks apply.</div>
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          {groupRecommendationsByCategory(recommendations.recommendations).map((group) => (
            <div key={group.key} style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <div
                style={{
                  fontSize: 11,
                  fontWeight: 700,
                  textTransform: "uppercase",
                  letterSpacing: "0.05em",
                  color: "var(--text-dim)",
                  borderBottom: "1px solid var(--border)",
                  paddingBottom: 4,
                  display: "flex",
                  justifyContent: "space-between",
                }}
              >
                <span>{group.label}</span>
                <span>{group.recommendations.length}</span>
              </div>
              {group.recommendations.map((rec, idx) => (
                <div
                  key={`${group.key}-${idx}`}
                  style={{
                    padding: "12px 14px",
                    background: "var(--bg-panel)",
                    border: "1px solid var(--border)",
                    display: "flex",
                    flexDirection: "column",
                    gap: 8,
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                    <span className={`risk-badge ${getPriorityBadgeClass(rec.priority)}`}>
                      {rec.priority}
                    </span>
                    <span
                      style={{
                        fontSize: 10,
                        fontFamily: "var(--font-mono)",
                        padding: "2px 6px",
                        background: "var(--bg-elevated)",
                        border: "1px solid var(--border)",
                        color: "var(--text-secondary)",
                      }}
                    >
                      {rec.category}
                    </span>
                    <span style={{ fontSize: 13, fontWeight: 600, color: "var(--text-primary)" }}>
                      {rec.title}
                    </span>
                    <span style={{ fontSize: 10, fontFamily: "var(--font-mono)", color: "var(--text-dim)", marginLeft: "auto" }}>
                      {rec.rule_id}
                    </span>
                  </div>

                  <div style={{ fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                    {rec.action}
                  </div>

                  {rec.triggers.length > 0 && (
                    <div style={{ display: "flex", gap: 6, flexWrap: "wrap", fontSize: 10 }}>
                      {rec.triggers.map((t, tIdx) => (
                        <span
                          key={tIdx}
                          style={{
                            padding: "2px 6px",
                            background: "var(--bg-elevated)",
                            border: "1px solid var(--border)",
                            color: "var(--text-dim)",
                          }}
                        >
                          {t.source}: {t.fact}
                        </span>
                      ))}
                    </div>
                  )}

                  {rec.affected_components.length > 0 && (
                    <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap", fontSize: 10 }}>
                      <span style={{ color: "var(--text-dim)" }}>Affected:</span>
                      {rec.affected_components.map((c, cIdx) => {
                        const parsed = parseProviderID(c.provider_id);
                        return (
                          <span
                            key={cIdx}
                            onClick={() => onSelectResource?.(c)}
                            style={{
                              fontFamily: "var(--font-mono)",
                              padding: "1px 6px",
                              background: "var(--bg-elevated)",
                              border: "1px solid var(--border-mid)",
                              color: "var(--text-primary)",
                              cursor: onSelectResource ? "pointer" : "default",
                            }}
                            title={`Inspect ${c.provider_id}`}
                          >
                            {parsed.name}
                          </span>
                        );
                      })}
                    </div>
                  )}

                  {rec.references &&
                    (rec.references.rule_references.length > 0 || rec.references.evidence_ids.length > 0) && (
                      <div style={{ fontSize: 10, color: "var(--text-dim)" }}>
                        {rec.references.rule_references.length > 0 && (
                          <span>Rules: {rec.references.rule_references.join(", ")}</span>
                        )}
                        {rec.references.rule_references.length > 0 && rec.references.evidence_ids.length > 0 && " · "}
                        {rec.references.evidence_ids.length > 0 && (
                          <span>Evidence: {rec.references.evidence_ids.length} ref(s)</span>
                        )}
                      </div>
                    )}

                  {rec.uncertainty_note && (
                    <div
                      style={{
                        fontSize: 11,
                        color: "var(--status-warn)",
                        background: "var(--status-warn-bg)",
                        border: "1px solid var(--status-warn-border)",
                        borderRadius: "var(--radius-sm)",
                        padding: "6px 10px",
                      }}
                    >
                      <strong>Uncertainty:</strong> {rec.uncertainty_note}
                    </div>
                  )}
                </div>
              ))}
            </div>
          ))}
        </div>
      )}
    </div>
  );
};

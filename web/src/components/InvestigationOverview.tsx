import React from "react";
import {
  AlertTriangle,
  GitBranch,
  ShieldAlert,
  ShieldCheck,
  Wrench,
} from "lucide-react";
import type { ChangeType, ImpactAnswer } from "../types";
import type { RiskDistribution } from "./investigationHelpers";
import {
  formatStatusLabel,
  getConfidenceBadgeClass,
  getRiskBadgeClass,
} from "./IntelligencePanels";
import { parseProviderID } from "../utils/resource";

interface InvestigationOverviewProps {
  answer: ImpactAnswer;
  changeType: ChangeType;
  changeDetails?: string;
  riskDistribution: RiskDistribution;
  analysisTimeLabel?: string | null;
  onJumpToActions?: () => void;
  onJumpToEvidence?: () => void;
}

export const InvestigationOverview: React.FC<InvestigationOverviewProps> = ({
  answer,
  changeType,
  changeDetails,
  riskDistribution,
  analysisTimeLabel,
  onJumpToActions,
  onJumpToEvidence,
}) => {
  const parsedTarget = parseProviderID(answer.target.provider_id);
  const intel = answer.intelligence;
  const effStatus = intel?.status ?? answer.completeness?.status ?? "COMPLETE";
  const statusDotColor =
    effStatus === "DEGRADED"
      ? "var(--status-error)"
      : effStatus === "PARTIAL"
      ? "var(--status-warn)"
      : "var(--status-ok)";

  const risk = intel?.risk;
  const confidence = intel?.confidence;
  const recCount = intel?.recommendations?.recommendations.length ?? 0;
  const uncertainties = intel?.explanation?.uncertainties_and_limitations ?? [];
  const warnings = intel?.warnings ?? [];
  const diagnosticsWarnings = (answer.diagnostics ?? []).filter(
    (d) => d.severity === "WARNING" || d.severity === "ERROR"
  );
  const hasWarningsOrUnknowns =
    (answer.completeness && !answer.completeness.is_complete) ||
    warnings.length > 0 ||
    uncertainties.length > 0 ||
    diagnosticsWarnings.length > 0;

  const resolvedEvidenceCount = (intel?.explanation?.supporting_evidence ?? []).filter(
    (e) => e.resolved
  ).length;
  const totalEvidenceRefs =
    intel?.explanation?.supporting_evidence.length ?? answer.evidence?.length ?? 0;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 12, marginBottom: 18 }}>
      {/* Change Identity & Overall Impact Summary */}
      <div
        style={{
          padding: "16px 18px",
          background: "var(--bg-surface)",
          border: "1px solid var(--border)",
          borderRadius: "var(--radius-md)",
          boxShadow: "var(--shadow-sm)",
          display: "flex",
          flexDirection: "column",
          gap: 10,
        }}
      >
        <div
          style={{
            display: "flex",
            alignItems: "flex-start",
            justifyContent: "space-between",
            gap: 12,
            flexWrap: "wrap",
          }}
        >
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              <span className="page-section-label" style={{ margin: 0 }}>
                Investigating Change
              </span>
              <span
                className="risk-badge medium"
                style={{ fontFamily: "var(--font-mono)", fontSize: 10 }}
              >
                {answer.change_assessment?.change_type ?? changeType}
              </span>
              {changeDetails && changeDetails.trim() !== "" && (
                <span
                  style={{
                    fontSize: 11,
                    fontFamily: "var(--font-mono)",
                    color: "var(--text-secondary)",
                    background: "var(--bg-elevated)",
                    border: "1px solid var(--border)",
                    padding: "1px 6px",
                  }}
                >
                  {changeDetails}
                </span>
              )}
            </div>
            <div className="results-resource-name" style={{ marginTop: 4 }}>
              {parsedTarget.name}
            </div>
            <div className="results-resource-meta">
              <span>{answer.target.resource_type}</span>
              {parsedTarget.cluster && (
                <>
                  <span className="results-meta-sep">|</span>
                  <span>cluster: {parsedTarget.cluster}</span>
                </>
              )}
              {parsedTarget.namespace && (
                <>
                  <span className="results-meta-sep">|</span>
                  <span>namespace: {parsedTarget.namespace}</span>
                </>
              )}
              <span className="results-meta-sep">|</span>
              <span style={{ color: "var(--text-dim)" }}>{answer.target.provider_id}</span>
            </div>
          </div>

          <div className="results-status">
            <div className="results-status-dot" style={{ background: statusDotColor }} />
            <span className="results-status-label">{formatStatusLabel(effStatus)}</span>
            {analysisTimeLabel && (
              <span className="results-status-time">{analysisTimeLabel}</span>
            )}
          </div>
        </div>

        {(intel?.explanation?.overall_summary || answer.change_assessment?.impact_nature) && (
          <div
            style={{
              paddingTop: 8,
              borderTop: "1px solid var(--border)",
              fontSize: 12,
              color: "var(--text-secondary)",
              lineHeight: 1.5,
            }}
          >
            {intel?.explanation?.overall_summary && (
              <div style={{ color: "var(--text-primary)", marginBottom: 4 }}>
                {intel.explanation.overall_summary}
              </div>
            )}
            {answer.change_assessment?.impact_nature && (
              <div style={{ fontSize: 11, color: "var(--text-dim)" }}>
                Change semantics: {answer.change_assessment.impact_nature}
              </div>
            )}
          </div>
        )}
      </div>

      {/* 4 Decision-Value KPI Blocks */}
      <div className="summary-grid" style={{ marginBottom: 0 }}>
        <div className="summary-stat">
          <GitBranch size={20} className="summary-stat-icon" />
          <div className="summary-stat-body">
            <div className="summary-stat-value">{answer.summary.impacted_count}</div>
            <div className="summary-stat-label">Affected Components</div>
            <div style={{ fontSize: 10, color: "var(--text-dim)", marginTop: 2 }}>
              {answer.summary.direct_count} direct · {answer.summary.indirect_count} indirect ·{" "}
              {answer.summary.max_depth} max {answer.summary.max_depth === 1 ? "hop" : "hops"}
            </div>
          </div>
        </div>

        <div
          className="summary-stat"
          style={{
            borderLeft: risk
              ? `3px solid var(--risk-${getRiskBadgeClass(risk.level)})`
              : undefined,
          }}
        >
          <ShieldAlert
            size={20}
            className="summary-stat-icon"
            style={{
              color: risk ? `var(--risk-${getRiskBadgeClass(risk.level)})` : undefined,
            }}
          />
          <div className="summary-stat-body" style={{ width: "100%" }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6 }}>
              <div className="summary-stat-value">
                {risk ? (
                  <>
                    {risk.score}
                    <span style={{ fontSize: 11, color: "var(--text-dim)", fontWeight: 400 }}>/100</span>
                  </>
                ) : (
                  "—"
                )}
              </div>
              {risk && (
                <span className={`risk-badge ${getRiskBadgeClass(risk.level)}`}>{risk.level}</span>
              )}
            </div>
            <div className="summary-stat-label">Structural Risk</div>
            <div style={{ fontSize: 10, color: "var(--text-dim)", marginTop: 2 }}>
              {riskDistribution.CRITICAL > 0 && `${riskDistribution.CRITICAL} CRIT · `}
              {riskDistribution.HIGH} HIGH · {riskDistribution.MEDIUM} MED · {riskDistribution.LOW} LOW
            </div>
          </div>
        </div>

        <div
          className="summary-stat"
          onClick={onJumpToEvidence}
          style={{
            cursor: onJumpToEvidence ? "pointer" : "default",
            borderLeft: confidence
              ? `3px solid var(--risk-${getConfidenceBadgeClass(confidence.level)})`
              : undefined,
          }}
        >
          <ShieldCheck
            size={20}
            className="summary-stat-icon"
            style={{
              color: confidence
                ? `var(--risk-${getConfidenceBadgeClass(confidence.level)})`
                : undefined,
            }}
          />
          <div className="summary-stat-body" style={{ width: "100%" }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6 }}>
              <div className="summary-stat-value">
                {confidence ? (
                  <>
                    {confidence.score}
                    <span style={{ fontSize: 11, color: "var(--text-dim)", fontWeight: 400 }}>/100</span>
                  </>
                ) : (
                  "—"
                )}
              </div>
              {confidence && (
                <span className={`risk-badge ${getConfidenceBadgeClass(confidence.level)}`}>
                  {confidence.level}
                </span>
              )}
            </div>
            <div className="summary-stat-label">Evidence Confidence</div>
            <div style={{ fontSize: 10, color: "var(--text-dim)", marginTop: 2 }}>
              {resolvedEvidenceCount}/{totalEvidenceRefs} evidence resolved
            </div>
          </div>
        </div>

        <div
          className="summary-stat"
          onClick={onJumpToActions}
          style={{ cursor: onJumpToActions ? "pointer" : "default" }}
        >
          <Wrench size={20} className="summary-stat-icon" />
          <div className="summary-stat-body">
            <div className="summary-stat-value">{recCount}</div>
            <div className="summary-stat-label">Pre-Change Actions</div>
            <div style={{ fontSize: 10, color: "var(--text-dim)", marginTop: 2 }}>
              {uncertainties.length} unknown{uncertainties.length === 1 ? "" : "s"} ·{" "}
              {warnings.length + diagnosticsWarnings.length} warning
              {warnings.length + diagnosticsWarnings.length === 1 ? "" : "s"}
            </div>
          </div>
        </div>
      </div>

      {/* Consolidated Warnings & Unknowns */}
      {hasWarningsOrUnknowns && (
        <div
          style={{
            padding: "10px 14px",
            background: "var(--status-warn-bg)",
            border: "1px solid var(--status-warn-border)",
            borderRadius: "var(--radius-sm)",
            color: "var(--status-warn)",
            fontSize: 12,
            display: "flex",
            flexDirection: "column",
            gap: 4,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 600 }}>
            <AlertTriangle size={15} style={{ flexShrink: 0, color: "var(--status-warn)" }} />
            <span>Warnings, Partial Coverage & Unknowns</span>
          </div>
          {answer.completeness && !answer.completeness.is_complete && (
            <div style={{ fontSize: 11, color: "var(--text-secondary)", paddingLeft: 23 }}>
              Completeness: <strong>{answer.completeness.status}</strong>
              {answer.completeness.reasons?.length
                ? ` (${answer.completeness.reasons.join(", ")})`
                : ""}
            </div>
          )}
          {warnings.map((w, idx) => (
            <div key={`w-${idx}`} style={{ fontSize: 11, color: "var(--text-secondary)", paddingLeft: 23 }}>
              <code>[{w.code}]</code> {w.message}
            </div>
          ))}
          {uncertainties.slice(0, 3).map((u, idx) => (
            <div key={`u-${idx}`} style={{ fontSize: 11, color: "var(--text-secondary)", paddingLeft: 23 }}>
              <code>[{u.rule_id}]</code> {u.message}
            </div>
          ))}
          {uncertainties.length > 3 && (
            <div style={{ fontSize: 11, color: "var(--text-dim)", paddingLeft: 23 }}>
              +{uncertainties.length - 3} more uncertainty item(s) in Evidence &amp; Diagnostics
            </div>
          )}
        </div>
      )}
    </div>
  );
};

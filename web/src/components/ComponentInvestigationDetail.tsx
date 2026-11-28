import React from "react";
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle,
  ExternalLink,
  GitBranch,
  HelpCircle,
  ShieldAlert,
  Wrench,
} from "lucide-react";
import type { ResourceIdentity } from "../types";
import type { AffectedComponentViewModel } from "./investigationHelpers";
import {
  getConfidenceBadgeClass,
  getPriorityBadgeClass,
  getRiskBadgeClass,
} from "./IntelligencePanels";
import { parseProviderID } from "../utils/resource";

interface ComponentInvestigationDetailProps {
  component: AffectedComponentViewModel | null;
  targetName: string;
  onInspectAsTarget?: (res: ResourceIdentity) => void;
  onJumpToActions?: () => void;
}

export const ComponentInvestigationDetail: React.FC<ComponentInvestigationDetailProps> = ({
  component,
  targetName,
  onInspectAsTarget,
  onJumpToActions,
}) => {
  if (!component) {
    return (
      <div
        style={{
          padding: "28px 18px",
          background: "var(--bg-surface)",
          border: "1px solid var(--border)",
          borderRadius: "var(--radius-md)",
          textAlign: "center",
          color: "var(--text-dim)",
          fontSize: 13,
        }}
      >
        Select an affected component from the list to inspect its dependency path, risk drivers,
        supporting evidence, and recommended checks.
      </div>
    );
  }

  const expl = component.explanation;
  const propagationPaths = expl?.paths ?? [];

  return (
    <div
      style={{
        padding: "16px",
        background: "var(--bg-surface)",
        border: "1px solid var(--border)",
        borderRadius: "var(--radius-md)",
        boxShadow: "var(--shadow-sm)",
        display: "flex",
        flexDirection: "column",
        gap: 14,
      }}
    >
      {/* Header */}
      <div style={{ borderBottom: "1px solid var(--border)", paddingBottom: 12 }}>
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 8,
            flexWrap: "wrap",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <span className={`risk-badge ${getRiskBadgeClass(component.riskLevel)}`}>
              {component.riskLevel}
              {component.riskScore !== null ? ` (${component.riskScore})` : ""}
            </span>
            <span className={`risk-badge ${component.isDirect ? "high" : "medium"}`}>
              {component.isDirect ? "DIRECT (1 HOP)" : `INDIRECT (${component.depth} HOPS)`}
            </span>
            <span className={`risk-badge ${getConfidenceBadgeClass(component.confidenceLevel)}`}>
              CONFIDENCE: {component.confidenceLevel}
            </span>
          </div>
          {onInspectAsTarget && (
            <button
              type="button"
              className="graph-ctrl-btn"
              onClick={() => onInspectAsTarget(component.resource)}
              style={{
                padding: "4px 10px",
                fontSize: 12,
              }}
              title="Re-run investigation with this component as the changed target"
            >
              <ExternalLink size={11} />
              Pivot Target
            </button>
          )}
        </div>

        <div
          style={{
            marginTop: 8,
            fontSize: 15,
            fontWeight: 600,
            fontFamily: "var(--font-mono)",
            color: "var(--text-primary)",
          }}
        >
          {component.name}
        </div>
        <div style={{ fontSize: 11, color: "var(--text-dim)", marginTop: 2 }}>
          {component.resource.resource_type}
          {component.cluster ? ` · cluster: ${component.cluster}` : ""}
          {component.namespace ? ` · ns: ${component.namespace}` : ""}
          {" · "}
          <span style={{ fontFamily: "var(--font-mono)" }}>{component.resource.provider_id}</span>
        </div>
      </div>

      {/* Why it is affected */}
      <div>
        <div
          style={{
            fontSize: 11,
            fontWeight: 600,
            color: "var(--text-dim)",
            textTransform: "uppercase",
            letterSpacing: "0.04em",
            marginBottom: 6,
            display: "flex",
            alignItems: "center",
            gap: 6,
          }}
        >
          <ShieldAlert size={13} />
          <span>Why It Is Affected</span>
        </div>
        <div style={{ fontSize: 12, color: "var(--text-primary)", lineHeight: 1.5, marginBottom: 8 }}>
          {component.shortReason}
        </div>

        {expl && expl.reasons.length > 0 && (
          <div style={{ display: "flex", flexDirection: "column", gap: 4, marginBottom: 8 }}>
            {expl.reasons.map((r, idx) => (
              <div key={idx} style={{ fontSize: 11, color: "var(--text-secondary)", display: "flex", gap: 6 }}>
                <span className="risk-badge low" style={{ fontSize: 9, flexShrink: 0 }}>
                  {r.category}
                </span>
                <span>
                  <code style={{ color: "var(--text-primary)" }}>{r.rule_id}</code>: {r.text}
                </span>
              </div>
            ))}
          </div>
        )}

        {component.riskFactors.length > 0 && (
          <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
            {component.riskFactors.map((f, idx) => (
              <span
                key={idx}
                style={{
                  fontSize: 10,
                  padding: "2px 6px",
                  background: "var(--bg-elevated)",
                  border: "1px solid var(--border)",
                  color: "var(--text-secondary)",
                }}
              >
                <strong style={{ color: "var(--text-primary)" }}>+{f.points}</strong> {f.description}
              </span>
            ))}
          </div>
        )}
      </div>

      {/* Human-readable dependency path */}
      <div>
        <div
          style={{
            fontSize: 11,
            fontWeight: 600,
            color: "var(--text-dim)",
            textTransform: "uppercase",
            letterSpacing: "0.04em",
            marginBottom: 6,
            display: "flex",
            alignItems: "center",
            gap: 6,
          }}
        >
          <GitBranch size={13} />
          <span>Dependency Path from {targetName}</span>
        </div>

        {propagationPaths.length > 0 ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {propagationPaths.map((p, idx) => (
              <div
                key={idx}
                style={{
                  padding: "8px 10px",
                  background: "var(--bg-elevated)",
                  border: "1px solid var(--border)",
                  fontSize: 11,
                  display: "flex",
                  flexDirection: "column",
                  gap: 6,
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                  {p.chain.map((node, nIdx) => {
                    const parsed = parseProviderID(node.provider_id);
                    const rel = p.relationships[nIdx];
                    return (
                      <React.Fragment key={nIdx}>
                        <span
                          className={`path-node${nIdx === 0 ? " target-node" : ""}`}
                          title={node.provider_id}
                        >
                          {parsed.name}
                        </span>
                        {rel && (
                          <span
                            style={{
                              display: "inline-flex",
                              alignItems: "center",
                              gap: 4,
                              color: "var(--text-dim)",
                            }}
                          >
                            <ArrowRight size={11} />
                            <span className="path-edge">
                              {rel.kind} ({rel.state})
                            </span>
                            <ArrowRight size={11} />
                          </span>
                        )}
                      </React.Fragment>
                    );
                  })}
                </div>
                {p.summary && (
                  <div style={{ color: "var(--text-secondary)", fontSize: 11 }}>{p.summary}</div>
                )}
              </div>
            ))}
          </div>
        ) : component.paths.length > 0 ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            {component.paths.map((p, idx) => (
              <div
                key={idx}
                style={{
                  padding: "8px 10px",
                  background: "var(--bg-elevated)",
                  border: "1px solid var(--border)",
                  fontSize: 11,
                  display: "flex",
                  alignItems: "center",
                  gap: 6,
                  flexWrap: "wrap",
                }}
              >
                {p.resources.map((node, nIdx) => {
                  const parsed = parseProviderID(node.provider_id);
                  const rel = p.relationships[nIdx];
                  return (
                    <React.Fragment key={nIdx}>
                      <span
                        className={`path-node${nIdx === 0 ? " target-node" : ""}`}
                        title={node.provider_id}
                      >
                        {parsed.name}
                      </span>
                      {rel && (
                        <>
                          <ArrowRight size={11} style={{ color: "var(--text-dim)" }} />
                          <span className="path-edge">{rel.kind}</span>
                          <ArrowRight size={11} style={{ color: "var(--text-dim)" }} />
                        </>
                      )}
                    </React.Fragment>
                  );
                })}
              </div>
            ))}
          </div>
        ) : (
          <div style={{ fontSize: 11, color: "var(--text-dim)" }}>
            No explicit multi-hop path records attached.
          </div>
        )}
      </div>

      {/* Supporting Evidence & Uncertainties */}
      <div>
        <div
          style={{
            fontSize: 11,
            fontWeight: 600,
            color: "var(--text-dim)",
            textTransform: "uppercase",
            letterSpacing: "0.04em",
            marginBottom: 6,
            display: "flex",
            alignItems: "center",
            gap: 6,
          }}
        >
          <HelpCircle size={13} />
          <span>Supporting Evidence &amp; Uncertainties</span>
        </div>

        {component.unresolvedEvidenceCount > 0 && (
          <div
            style={{
              padding: "8px 10px",
              marginBottom: 8,
              background: "var(--status-warn-bg)",
              border: "1px solid var(--status-warn-border)",
              borderRadius: "var(--radius-sm)",
              color: "var(--status-warn)",
              fontSize: 12,
              display: "flex",
              alignItems: "center",
              gap: 6,
            }}
          >
            <AlertTriangle size={13} style={{ flexShrink: 0 }} />
            <span>
              {component.unresolvedEvidenceCount} evidence reference(s) on this path could not be
              resolved to observed telemetry.
            </span>
          </div>
        )}

        {component.evidenceRefs.length === 0 ? (
          <div style={{ fontSize: 11, color: "var(--text-dim)" }}>
            No edge observation evidence attached to this component's path.
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            {component.evidenceRefs.map((ev, idx) => (
              <div
                key={idx}
                style={{
                  padding: "6px 8px",
                  background: "var(--bg-elevated)",
                  border: "1px solid var(--border)",
                  fontSize: 11,
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 8,
                  flexWrap: "wrap",
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  {ev.resolved ? (
                    <CheckCircle size={12} style={{ color: "var(--status-ok)" }} />
                  ) : (
                    <AlertTriangle size={12} style={{ color: "var(--status-warn)" }} />
                  )}
                  <span style={{ fontFamily: "var(--font-mono)", color: "var(--text-primary)" }}>
                    {ev.observation_type || "UNRESOLVED"}
                  </span>
                  {ev.provider && (
                    <span style={{ color: "var(--text-secondary)" }}>
                      {ev.provider}/{ev.collector || "collector"}
                    </span>
                  )}
                </div>
                <span style={{ fontFamily: "var(--font-mono)", fontSize: 10, color: "var(--text-dim)" }}>
                  {ev.observed_at ? ev.observed_at : ev.id.slice(0, 12)}
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Linked Recommended Actions */}
      {component.linkedRecommendations.length > 0 && (
        <div>
          <div
            style={{
              fontSize: 11,
              fontWeight: 600,
              color: "var(--text-dim)",
              textTransform: "uppercase",
              letterSpacing: "0.04em",
              marginBottom: 6,
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
            }}
          >
            <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
              <Wrench size={13} />
              <span>Recommended Actions ({component.linkedRecommendations.length})</span>
            </span>
            {onJumpToActions && (
              <button
                type="button"
                className="tab-btn"
                onClick={onJumpToActions}
                style={{ padding: "2px 6px", fontSize: 10, border: "1px solid var(--border)" }}
              >
                View Full Action Plan
              </button>
            )}
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            {component.linkedRecommendations.map((rec, idx) => (
              <div
                key={idx}
                style={{
                  padding: "8px 10px",
                  background: "var(--bg-elevated)",
                  border: "1px solid var(--border)",
                  fontSize: 11,
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 6, marginBottom: 4 }}>
                  <span className={`risk-badge ${getPriorityBadgeClass(rec.priority)}`}>
                    {rec.priority}
                  </span>
                  <strong style={{ color: "var(--text-primary)" }}>{rec.title}</strong>
                </div>
                <div style={{ color: "var(--text-secondary)", lineHeight: 1.4 }}>{rec.action}</div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};

//! WhatBreaks Deterministic Engineering Recommendations Engine
//!
//! Converts an authoritative [`ImpactAnswer`] together with derived
//! [`BlastRadiusRisk`], [`AnalysisConfidence`], and [`ImpactExplanation`]
//! outputs into grounded, scenario-specific engineering recommendations.
//!
//! # Design Principles
//!
//! - **No Independent Traversal**: Consumes existing analysis outputs and
//!   never performs graph traversal, pathfinding, or impact calculation.
//! - **Grounded in Actual Facts**: Never fabricates affected components,
//!   metrics, telemetry, dependencies, or infrastructure capabilities.
//! - **Uncertainty-Aware**: When analysis completeness is `Partial` or
//!   `Degraded`, or confidence is `Low`, recommendations prioritize validating
//!   assumptions and gathering missing evidence using conditional language.
//! - **Deterministic & Deduplicated**: Identical inputs always produce
//!   identical recommendations in canonical `(priority desc, category asc, rule_id asc)` order.

use std::collections::{BTreeSet, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::answer::ImpactAnswer;
use crate::confidence::{AnalysisConfidence, ConfidenceLevel};
use crate::diagnostic::CompletenessStatus;
use crate::evidence::EvidenceId;
use crate::explain::ImpactExplanation;
use crate::history::RelationshipState;
use crate::impact::ChangeType;
use crate::resource::ResourceIdentity;
use crate::risk::{BlastRadiusRisk, RiskLevel};

// ---------------------------------------------------------------------------
// Canonical Sorting Helpers
// ---------------------------------------------------------------------------

#[inline]
fn resource_key(id: &ResourceIdentity) -> (&str, &str, &str) {
    (
        id.provider.as_str(),
        id.resource_type.as_str(),
        &id.provider_id,
    )
}

fn dedup_sort_resources(
    resources: impl IntoIterator<Item = ResourceIdentity>,
) -> Vec<ResourceIdentity> {
    let set: HashSet<ResourceIdentity> = resources.into_iter().collect();
    let mut vec: Vec<ResourceIdentity> = set.into_iter().collect();
    vec.sort_by(|a, b| resource_key(a).cmp(&resource_key(b)));
    vec
}

fn dedup_sort_evidence_ids(ids: impl IntoIterator<Item = EvidenceId>) -> Vec<EvidenceId> {
    let set: HashSet<EvidenceId> = ids.into_iter().collect();
    let mut vec: Vec<EvidenceId> = set.into_iter().collect();
    vec.sort_by_key(|id| id.as_uuid());
    vec
}

// ---------------------------------------------------------------------------
// Public Types
// ---------------------------------------------------------------------------

/// Urgency tier of an engineering recommendation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RecommendationPriority {
    Low,
    Medium,
    High,
    Critical,
}

impl RecommendationPriority {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "LOW",
            Self::Medium => "MEDIUM",
            Self::High => "HIGH",
            Self::Critical => "CRITICAL",
        }
    }

    pub const fn rank(self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
            Self::Critical => 3,
        }
    }
}

impl PartialOrd for RecommendationPriority {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RecommendationPriority {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl fmt::Display for RecommendationPriority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Action category for an engineering recommendation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RecommendationCategory {
    Validation,
    Monitoring,
    Isolation,
    Rollback,
    DependencyReview,
    Testing,
    Investigation,
}

impl RecommendationCategory {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Validation => "VALIDATION",
            Self::Monitoring => "MONITORING",
            Self::Isolation => "ISOLATION",
            Self::Rollback => "ROLLBACK",
            Self::DependencyReview => "DEPENDENCY_REVIEW",
            Self::Testing => "TESTING",
            Self::Investigation => "INVESTIGATION",
        }
    }
}

impl fmt::Display for RecommendationCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Factual analysis condition that triggered a recommendation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RecommendationTrigger {
    /// Analysis source (e.g. `"RISK"`, `"CONFIDENCE"`, `"COMPLETENESS"`, `"TOPOLOGY"`).
    pub source: String,
    /// Specific factual condition observed.
    pub fact: String,
}

impl RecommendationTrigger {
    pub fn new(source: impl Into<String>, fact: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            fact: fact.into(),
        }
    }
}

/// Evidence and rule references grounding a recommendation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RecommendationEvidence {
    /// Supporting or unresolved evidence IDs cited from the analysis.
    pub evidence_ids: Vec<EvidenceId>,
    /// Upstream rule IDs or diagnostic codes that contributed to this recommendation.
    pub rule_references: Vec<String>,
}

/// A single grounded, actionable engineering recommendation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineeringRecommendation {
    /// Stable rule identifier (e.g. `REC-ROLLBACK-HIGH-RISK`).
    pub rule_id: String,
    pub category: RecommendationCategory,
    pub priority: RecommendationPriority,
    pub title: String,
    pub action: String,
    pub triggers: Vec<RecommendationTrigger>,
    pub affected_components: Vec<ResourceIdentity>,
    pub references: RecommendationEvidence,
    pub uncertainty_note: Option<String>,
}

/// Complete, deterministically ordered set of recommendations for an impact analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecommendationSet {
    pub target: ResourceIdentity,
    pub summary: String,
    pub recommendations: Vec<EngineeringRecommendation>,
}

// ---------------------------------------------------------------------------
// RecommendationEngine
// ---------------------------------------------------------------------------

/// Stateless, deterministic engineering recommendations engine.
#[derive(Debug, Clone, Copy, Default)]
pub struct RecommendationEngine;

impl RecommendationEngine {
    /// Generate a grounded [`RecommendationSet`] from authoritative analysis outputs.
    pub fn generate(
        answer: &ImpactAnswer,
        risk: &BlastRadiusRisk,
        confidence: &AnalysisConfidence,
        explanation: &ImpactExplanation,
    ) -> RecommendationSet {
        let mut recs: Vec<EngineeringRecommendation> = Vec::new();
        let mut seen_rule_ids: HashSet<String> = HashSet::new();

        let mut push_rec = |mut rec: EngineeringRecommendation| {
            if seen_rule_ids.insert(rec.rule_id.clone()) {
                rec.affected_components = dedup_sort_resources(rec.affected_components);
                rec.references.evidence_ids = dedup_sort_evidence_ids(rec.references.evidence_ids);
                let rule_refs: BTreeSet<String> =
                    rec.references.rule_references.into_iter().collect();
                rec.references.rule_references = rule_refs.into_iter().collect();
                let triggers: BTreeSet<RecommendationTrigger> = rec.triggers.into_iter().collect();
                rec.triggers = triggers.into_iter().collect();
                recs.push(rec);
            }
        };

        let is_incomplete = answer.completeness.status != CompletenessStatus::Complete;
        let change_type = answer.change_assessment.as_ref().map(|ca| ca.change_type);

        let all_impacted: Vec<ResourceIdentity> = answer
            .impacted_resources
            .iter()
            .map(|ir| ir.resource.clone())
            .collect();
        let direct_impacted: Vec<ResourceIdentity> = answer
            .impacted_resources
            .iter()
            .filter(|ir| ir.depth == 1)
            .map(|ir| ir.resource.clone())
            .collect();
        let indirect_impacted: Vec<ResourceIdentity> = answer
            .impacted_resources
            .iter()
            .filter(|ir| ir.depth > 1)
            .map(|ir| ir.resource.clone())
            .collect();

        let resolved_evidence_ids: Vec<EvidenceId> = explanation
            .supporting_evidence
            .iter()
            .filter(|e| e.resolved)
            .map(|e| e.id)
            .collect();
        let unresolved_evidence_ids: Vec<EvidenceId> = explanation
            .supporting_evidence
            .iter()
            .filter(|e| !e.resolved)
            .map(|e| e.id)
            .collect();

        let incomplete_uncertainty_note = if is_incomplete {
            Some(format!(
                "Analysis completeness is {} (confidence: {}, {}/100); unmodeled dependencies or impacts may exist.",
                answer.completeness.status.as_str(),
                confidence.level.as_str(),
                confidence.score
            ))
        } else {
            None
        };

        // 1. Zero impacted & complete -> baseline validation only
        if answer.impacted_resources.is_empty()
            && !is_incomplete
            && confidence.level != ConfidenceLevel::Low
        {
            let lim_note = answer
                .change_assessment
                .as_ref()
                .and_then(|ca| ca.limitations.first().cloned());
            push_rec(EngineeringRecommendation {
                rule_id: "REC-NOOP-COMPLETE".to_string(),
                category: RecommendationCategory::Validation,
                priority: RecommendationPriority::Low,
                title: "Perform standard target pre-change check".to_string(),
                action: format!(
                    "No impacted dependents were observed for '{}' ({}) under COMPLETE coverage. Verify target health checks before applying the change.",
                    answer.target.provider_id, answer.target.resource_type
                ),
                triggers: vec![
                    RecommendationTrigger::new("TOPOLOGY", "0 impacted resources identified"),
                    RecommendationTrigger::new("COMPLETENESS", "Analysis completeness is COMPLETE"),
                ],
                affected_components: vec![answer.target.clone()],
                references: RecommendationEvidence {
                    evidence_ids: resolved_evidence_ids.clone(),
                    rule_references: vec!["EXP-TARGET-ZERO".to_string()],
                },
                uncertainty_note: lim_note,
            });
        }

        // 2. Incomplete coverage or low confidence -> Investigation first
        if is_incomplete || confidence.level == ConfidenceLevel::Low {
            let priority = if answer.completeness.status == CompletenessStatus::Degraded
                || confidence.level == ConfidenceLevel::Low
            {
                RecommendationPriority::Critical
            } else {
                RecommendationPriority::High
            };

            let mut rule_refs: Vec<String> =
                answer.diagnostics.iter().map(|d| d.code.clone()).collect();
            for cf in &confidence.factors {
                if cf.delta <= 0 {
                    rule_refs.push(cf.rule_id.clone());
                }
            }
            if is_incomplete {
                rule_refs.push("EXP-INCOMPLETE".to_string());
            }

            let mut triggers = Vec::new();
            if is_incomplete {
                triggers.push(RecommendationTrigger::new(
                    "COMPLETENESS",
                    format!(
                        "Analysis completeness is {}",
                        answer.completeness.status.as_str()
                    ),
                ));
            }
            if confidence.level == ConfidenceLevel::Low {
                triggers.push(RecommendationTrigger::new(
                    "CONFIDENCE",
                    format!("Confidence is LOW ({}/100)", confidence.score),
                ));
            }

            push_rec(EngineeringRecommendation {
                rule_id: "REC-INVESTIGATE-INCOMPLETE".to_string(),
                category: RecommendationCategory::Investigation,
                priority,
                title: "Investigate coverage gaps and validate assumptions before proceeding"
                    .to_string(),
                action: format!(
                    "Analysis for '{}' has {} completeness (confidence: {}, {}/100). Verify unobserved scopes, unresolved references, and diagnostic findings before executing the change.",
                    answer.target.provider_id,
                    answer.completeness.status.as_str(),
                    confidence.level.as_str(),
                    confidence.score
                ),
                triggers,
                affected_components: vec![answer.target.clone()],
                references: RecommendationEvidence {
                    evidence_ids: unresolved_evidence_ids.clone(),
                    rule_references: rule_refs,
                },
                uncertainty_note: Some(
                    "Recommendations cannot rule out unobserved dependents while analysis coverage is incomplete."
                        .to_string(),
                ),
            });
        }

        // 3. Missing or unresolved evidence -> gather/refresh evidence
        let has_unbacked_evidence_factor = confidence.factors.iter().any(|f| {
            matches!(
                f.rule_id.as_str(),
                "C-REL-NO-EVIDENCE" | "C-FACT-UNBACKED" | "C-FACT-MISSING" | "C-REL-MISSING"
            )
        });
        if !unresolved_evidence_ids.is_empty()
            || (!answer.impacted_resources.is_empty() && answer.evidence.is_empty())
            || has_unbacked_evidence_factor
        {
            let priority =
                if confidence.level == ConfidenceLevel::Low || unresolved_evidence_ids.len() >= 2 {
                    RecommendationPriority::High
                } else {
                    RecommendationPriority::Medium
                };

            push_rec(EngineeringRecommendation {
                rule_id: "REC-EVIDENCE-REFRESH".to_string(),
                category: RecommendationCategory::Investigation,
                priority,
                title: "Collect or refresh supporting observation evidence".to_string(),
                action: format!(
                    "Evidence backing is incomplete ({} unresolved evidence reference(s), {} total evidence record(s)). Re-run discovery or inspect collector telemetry before relying on the blast radius.",
                    unresolved_evidence_ids.len(),
                    answer.evidence.len()
                ),
                triggers: vec![RecommendationTrigger::new(
                    "EVIDENCE",
                    format!(
                        "{} unresolved reference(s); {} resolved evidence record(s)",
                        unresolved_evidence_ids.len(),
                        resolved_evidence_ids.len()
                    ),
                )],
                affected_components: if all_impacted.is_empty() {
                    vec![answer.target.clone()]
                } else {
                    all_impacted.clone()
                },
                references: RecommendationEvidence {
                    evidence_ids: unresolved_evidence_ids,
                    rule_references: vec!["EXP-EVIDENCE-MISSING".to_string()],
                },
                uncertainty_note: Some(
                    "Missing or unresolvable evidence prevents confirming relationship backing."
                        .to_string(),
                ),
            });
        }

        // 4. Unknown relationship states -> Dependency review
        let unknown_rels: Vec<_> = answer
            .relationships
            .iter()
            .filter(|ar| ar.state == RelationshipState::Unknown)
            .collect();
        if !unknown_rels.is_empty() {
            let impacted_set: HashSet<&ResourceIdentity> = all_impacted.iter().collect();
            let mut affected_unknown = vec![answer.target.clone()];
            for ar in &unknown_rels {
                if impacted_set.contains(&ar.relationship.source) {
                    affected_unknown.push(ar.relationship.source.clone());
                }
                if impacted_set.contains(&ar.relationship.target) {
                    affected_unknown.push(ar.relationship.target.clone());
                }
            }

            let has_direct_unknown = unknown_rels.iter().any(|ar| {
                ar.relationship.source == answer.target || ar.relationship.target == answer.target
            });
            let priority = if has_direct_unknown || risk.level >= RiskLevel::High {
                RecommendationPriority::High
            } else {
                RecommendationPriority::Medium
            };

            push_rec(EngineeringRecommendation {
                rule_id: "REC-DEP-REVIEW-UNKNOWN".to_string(),
                category: RecommendationCategory::DependencyReview,
                priority,
                title: "Review unconfirmed (Unknown) dependency relationships".to_string(),
                action: format!(
                    "{} relationship(s) in the blast radius have Unknown operational state. Manually verify whether these dependencies are active before executing the change.",
                    unknown_rels.len()
                ),
                triggers: vec![RecommendationTrigger::new(
                    "RELATIONSHIP",
                    format!("{} relationship(s) in Unknown state", unknown_rels.len()),
                )],
                affected_components: affected_unknown,
                references: RecommendationEvidence {
                    evidence_ids: Vec::new(),
                    rule_references: vec![
                        "EXP-UNKNOWN".to_string(),
                        "R-STATE-UNKNOWN".to_string(),
                        "C-REL-UNKNOWN".to_string(),
                    ],
                },
                uncertainty_note: Some(
                    "Unknown relationships are not confirmed by recorded evidence and must not be treated as either confirmed or inactive."
                        .to_string(),
                ),
            });
        }

        // 5. High/Critical risk -> Rollback preparation
        if !answer.impacted_resources.is_empty() && risk.level >= RiskLevel::High {
            let priority = if risk.level == RiskLevel::Critical {
                RecommendationPriority::Critical
            } else {
                RecommendationPriority::High
            };
            let high_risk_components: Vec<ResourceIdentity> = risk
                .components
                .iter()
                .filter(|c| c.level >= RiskLevel::High)
                .map(|c| c.resource.clone())
                .collect();
            let affected = if high_risk_components.is_empty() {
                all_impacted.clone()
            } else {
                high_risk_components
            };

            push_rec(EngineeringRecommendation {
                rule_id: "REC-ROLLBACK-HIGH-RISK".to_string(),
                category: RecommendationCategory::Rollback,
                priority,
                title: format!(
                    "Prepare verified rollback plan for {} risk blast radius",
                    risk.level.as_str()
                ),
                action: format!(
                    "Overall structural risk is {} (score {}/100) affecting {} component(s). Document and verify a rollback procedure before applying the change.",
                    risk.level.as_str(),
                    risk.score,
                    answer.summary.impacted_count
                ),
                triggers: vec![RecommendationTrigger::new(
                    "RISK",
                    format!(
                        "Overall risk is {} ({}/100)",
                        risk.level.as_str(),
                        risk.score
                    ),
                )],
                affected_components: affected,
                references: RecommendationEvidence {
                    evidence_ids: resolved_evidence_ids.clone(),
                    rule_references: risk
                        .summary_factors
                        .iter()
                        .map(|f| f.rule_id.clone())
                        .collect(),
                },
                uncertainty_note: incomplete_uncertainty_note.clone(),
            });
        }

        // 6. Direct impacts -> Focused validation of direct dependents
        if !direct_impacted.is_empty() {
            let priority =
                if risk.level >= RiskLevel::High || change_type == Some(ChangeType::Delete) {
                    RecommendationPriority::High
                } else {
                    RecommendationPriority::Medium
                };

            push_rec(EngineeringRecommendation {
                rule_id: "REC-VALIDATE-DIRECT".to_string(),
                category: RecommendationCategory::Validation,
                priority,
                title: "Validate directly connected components before change execution"
                    .to_string(),
                action: format!(
                    "Verify interfaces, configuration, and expected behavior on {} directly exposed component(s) (depth 1) prior to cutover.",
                    direct_impacted.len()
                ),
                triggers: vec![RecommendationTrigger::new(
                    "TOPOLOGY",
                    format!("{} directly impacted component(s) at depth 1", direct_impacted.len()),
                )],
                affected_components: direct_impacted.clone(),
                references: RecommendationEvidence {
                    evidence_ids: resolved_evidence_ids.clone(),
                    rule_references: vec!["EXP-DIRECT".to_string()],
                },
                uncertainty_note: incomplete_uncertainty_note.clone(),
            });
        }

        // 7. Deep / multi-hop impacts -> Integration & regression testing
        if !indirect_impacted.is_empty() {
            let priority = if answer.summary.max_depth >= 3 && risk.level >= RiskLevel::High {
                RecommendationPriority::High
            } else {
                RecommendationPriority::Medium
            };

            push_rec(EngineeringRecommendation {
                rule_id: "REC-TEST-TRANSITIVE".to_string(),
                category: RecommendationCategory::Testing,
                priority,
                title: "Run integration and regression tests across multi-hop chains".to_string(),
                action: format!(
                    "Execute focused integration and end-to-end regression tests covering {} indirectly exposed component(s) up to hop depth {}.",
                    indirect_impacted.len(),
                    answer.summary.max_depth
                ),
                triggers: vec![RecommendationTrigger::new(
                    "TOPOLOGY",
                    format!(
                        "{} indirect component(s) up to max depth {}",
                        indirect_impacted.len(),
                        answer.summary.max_depth
                    ),
                )],
                affected_components: indirect_impacted,
                references: RecommendationEvidence {
                    evidence_ids: resolved_evidence_ids.clone(),
                    rule_references: vec!["EXP-INDIRECT".to_string(), "EXP-PATH".to_string()],
                },
                uncertainty_note: incomplete_uncertainty_note.clone(),
            });
        }

        // 8. Multiple propagation paths -> Review convergence / shared exposure points
        let multi_path_components: Vec<ResourceIdentity> = explanation
            .components
            .iter()
            .filter(|c| c.paths.len() >= 2)
            .map(|c| c.resource.clone())
            .collect();
        if !multi_path_components.is_empty() {
            let priority = if risk.level >= RiskLevel::High {
                RecommendationPriority::High
            } else {
                RecommendationPriority::Medium
            };

            push_rec(EngineeringRecommendation {
                rule_id: "REC-REVIEW-CONVERGENCE".to_string(),
                category: RecommendationCategory::DependencyReview,
                priority,
                title: "Review components exposed via multiple propagation paths".to_string(),
                action: format!(
                    "{} component(s) are reachable via multiple distinct dependency paths. Inspect all paths to ensure no secondary dependency path is overlooked.",
                    multi_path_components.len()
                ),
                triggers: vec![RecommendationTrigger::new(
                    "TOPOLOGY",
                    format!(
                        "{} component(s) with >= 2 propagation paths",
                        multi_path_components.len()
                    ),
                )],
                affected_components: multi_path_components,
                references: RecommendationEvidence {
                    evidence_ids: resolved_evidence_ids.clone(),
                    rule_references: vec!["R-PATH-MULTI".to_string(), "EXP-PATH".to_string()],
                },
                uncertainty_note: incomplete_uncertainty_note.clone(),
            });
        }

        // 9. Delete / Replace change semantics -> Consumer migration or rollover check
        if !answer.impacted_resources.is_empty() {
            match change_type {
                Some(ChangeType::Delete) => {
                    push_rec(EngineeringRecommendation {
                        rule_id: "REC-CHANGE-DELETE-CONSUMERS".to_string(),
                        category: RecommendationCategory::Validation,
                        priority: RecommendationPriority::High,
                        title: "Verify consumer migration or decoupling before deletion"
                            .to_string(),
                        action: format!(
                            "Target '{}' is proposed for DELETE. Confirm that {} affected consumer(s) are migrated or decoupled before removing the resource.",
                            answer.target.provider_id,
                            answer.summary.impacted_count
                        ),
                        triggers: vec![RecommendationTrigger::new(
                            "CHANGE_TYPE",
                            "Proposed change operation is DELETE",
                        )],
                        affected_components: if direct_impacted.is_empty() {
                            all_impacted.clone()
                        } else {
                            direct_impacted.clone()
                        },
                        references: RecommendationEvidence {
                            evidence_ids: resolved_evidence_ids.clone(),
                            rule_references: vec!["R-CHG-DELETE".to_string()],
                        },
                        uncertainty_note: incomplete_uncertainty_note.clone(),
                    });
                }
                Some(ChangeType::Replace) => {
                    let priority = if risk.level >= RiskLevel::High {
                        RecommendationPriority::High
                    } else {
                        RecommendationPriority::Medium
                    };
                    push_rec(EngineeringRecommendation {
                        rule_id: "REC-CHANGE-REPLACE-ROLLOVER".to_string(),
                        category: RecommendationCategory::Validation,
                        priority,
                        title: "Verify consumer reconnection and compatibility during replacement"
                            .to_string(),
                        action: format!(
                            "Target '{}' is proposed for REPLACE. Validate transient rollover handling and interface compatibility for affected direct consumers.",
                            answer.target.provider_id
                        ),
                        triggers: vec![RecommendationTrigger::new(
                            "CHANGE_TYPE",
                            "Proposed change operation is REPLACE",
                        )],
                        affected_components: if direct_impacted.is_empty() {
                            all_impacted.clone()
                        } else {
                            direct_impacted.clone()
                        },
                        references: RecommendationEvidence {
                            evidence_ids: resolved_evidence_ids.clone(),
                            rule_references: vec!["R-CHG-REPLACE".to_string()],
                        },
                        uncertainty_note: incomplete_uncertainty_note.clone(),
                    });
                }
                _ => {}
            }
        }

        // 10. Large blast radius -> Isolation / staged rollout
        if answer.summary.impacted_count >= 5 || answer.summary.direct_count >= 3 {
            let priority =
                if answer.summary.impacted_count >= 10 && risk.level == RiskLevel::Critical {
                    RecommendationPriority::Critical
                } else {
                    RecommendationPriority::High
                };

            push_rec(EngineeringRecommendation {
                rule_id: "REC-ISOLATE-BLAST-RADIUS".to_string(),
                category: RecommendationCategory::Isolation,
                priority,
                title: "Limit blast radius with staged rollout and isolation".to_string(),
                action: format!(
                    "Change affects {} total component(s) ({} direct). Stage the change incrementally and isolate affected consumers where operationally supported.",
                    answer.summary.impacted_count,
                    answer.summary.direct_count
                ),
                triggers: vec![RecommendationTrigger::new(
                    "TOPOLOGY",
                    format!(
                        "Blast radius includes {} impacted component(s) ({} direct)",
                        answer.summary.impacted_count, answer.summary.direct_count
                    ),
                )],
                affected_components: all_impacted.clone(),
                references: RecommendationEvidence {
                    evidence_ids: resolved_evidence_ids.clone(),
                    rule_references: risk
                        .summary_factors
                        .iter()
                        .filter(|f| {
                            f.rule_id.starts_with("R-OVR-SCALE")
                                || f.rule_id == "R-OVR-DIRECT-BREADTH"
                        })
                        .map(|f| f.rule_id.clone())
                        .collect(),
                },
                uncertainty_note: incomplete_uncertainty_note.clone(),
            });
        }

        // 11. Consolidated monitoring for any non-empty blast radius
        if !answer.impacted_resources.is_empty() {
            let priority = if risk.level >= RiskLevel::High {
                RecommendationPriority::High
            } else {
                RecommendationPriority::Medium
            };
            let mut monitored = vec![answer.target.clone()];
            if direct_impacted.is_empty() {
                monitored.extend(all_impacted);
            } else {
                monitored.extend(direct_impacted);
            }

            push_rec(EngineeringRecommendation {
                rule_id: "REC-MONITOR-EXPOSED".to_string(),
                category: RecommendationCategory::Monitoring,
                priority,
                title: "Monitor target and exposed components during change execution"
                    .to_string(),
                action: format!(
                    "Watch health, error, and connectivity signals on '{}' and its exposed dependents during and immediately after the change.",
                    answer.target.provider_id
                ),
                triggers: vec![RecommendationTrigger::new(
                    "TOPOLOGY",
                    format!(
                        "{} potentially impacted component(s) identified",
                        answer.summary.impacted_count
                    ),
                )],
                affected_components: monitored,
                references: RecommendationEvidence {
                    evidence_ids: resolved_evidence_ids,
                    rule_references: Vec::new(),
                },
                uncertainty_note: incomplete_uncertainty_note,
            });
        }

        // Deterministic sort: priority desc, category asc, rule_id asc
        recs.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| a.category.cmp(&b.category))
                .then_with(|| a.rule_id.cmp(&b.rule_id))
        });

        let summary = format!(
            "Generated {} deterministic recommendation(s) for '{}' (risk: {}, confidence: {}).",
            recs.len(),
            answer.target.provider_id,
            risk.level.as_str(),
            confidence.level.as_str()
        );

        RecommendationSet {
            target: answer.target.clone(),
            summary,
            recommendations: recs,
        }
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::answer::{
        AnswerEvidence, AnswerRelationship, ExplanationFact, ImpactPath, ImpactSummary,
    };
    use crate::confidence::ConfidenceEngine;
    use crate::diagnostic::{
        diagnostic_code, AnalysisCompleteness, Diagnostic, DiagnosticRelevance, DiagnosticSeverity,
    };
    use crate::evidence::{CollectorId, EvidenceSource, ObservationType};
    use crate::explain::ExplainEngine;
    use crate::impact::{ChangeAssessment, ImpactedResource};
    use crate::relationship::{Relationship, RelationshipKind};
    use crate::resource::{Provider, ResourceKind};
    use crate::risk::RiskEngine;
    use chrono::Utc;

    fn res(name: &str) -> ResourceIdentity {
        ResourceIdentity::new(
            Provider::new("internal"),
            ResourceKind::new("service"),
            name,
        )
    }

    fn make_evidence(id: EvidenceId) -> AnswerEvidence {
        AnswerEvidence::new(
            id,
            EvidenceSource::new(Provider::new("internal"), CollectorId::new("test")),
            Utc::now(),
            ObservationType::new("RUNTIME_CONNECTION"),
        )
    }

    fn base_answer(
        target: ResourceIdentity,
        impacted: Vec<ImpactedResource>,
        change_type: Option<ChangeType>,
        completeness: AnalysisCompleteness,
    ) -> ImpactAnswer {
        let direct = impacted.iter().filter(|i| i.depth == 1).count();
        let indirect = impacted.iter().filter(|i| i.depth > 1).count();
        let max_depth = impacted.iter().map(|i| i.depth).max().unwrap_or(0);
        let ca = change_type.map(|ct| ChangeAssessment {
            change_type: ct,
            impact_nature: "POTENTIAL_IMPACT".to_string(),
            assumptions: Vec::new(),
            limitations: vec!["Assumes no unmodeled fallback".to_string()],
        });
        ImpactAnswer::new(
            target,
            ImpactSummary::new(impacted.len(), direct, indirect, max_depth),
            impacted,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            ca,
            completeness,
            Vec::new(),
        )
    }

    fn run_all(answer: &ImpactAnswer) -> RecommendationSet {
        let risk = RiskEngine::evaluate(answer);
        let conf = ConfidenceEngine::evaluate(answer);
        let expl = ExplainEngine::explain(answer);
        RecommendationEngine::generate(answer, &risk, &conf, &expl)
    }

    #[test]
    fn test_1_no_impacts_complete_analysis() {
        let answer = base_answer(
            res("isolated-svc"),
            Vec::new(),
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );
        let set = run_all(&answer);
        assert_eq!(set.recommendations.len(), 1);
        assert_eq!(set.recommendations[0].rule_id, "REC-NOOP-COMPLETE");
        assert_eq!(set.recommendations[0].priority, RecommendationPriority::Low);
        assert_eq!(
            set.recommendations[0].category,
            RecommendationCategory::Validation
        );
    }

    #[test]
    fn test_2_high_critical_risk_generates_rollback() {
        let target = res("db");
        let c1 = res("api-1");
        let c2 = res("api-2");
        let c3 = res("api-3");
        let ev1 = EvidenceId::new();
        let r1 = Relationship::new(c1.clone(), target.clone(), RelationshipKind::CALLS);
        let ar1 = AnswerRelationship::new(r1.clone(), RelationshipState::Supported, vec![ev1]);
        let p1 = ImpactPath::new(vec![c1.clone(), target.clone()], vec![r1]);

        let mut answer = base_answer(
            target,
            vec![
                ImpactedResource::with_details(c1, 1, "DIRECT", "d1"),
                ImpactedResource::with_details(c2, 1, "DIRECT", "d1"),
                ImpactedResource::with_details(c3, 1, "DIRECT", "d1"),
            ],
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar1.clone()];
        answer.paths = vec![p1.clone()];
        answer.evidence = vec![make_evidence(ev1)];
        answer.explanation_facts = vec![ExplanationFact::new(p1, vec![ar1], vec![ev1])];

        let set = run_all(&answer);
        let rollback = set
            .recommendations
            .iter()
            .find(|r| r.rule_id == "REC-ROLLBACK-HIGH-RISK")
            .expect("expected rollback recommendation");
        assert_eq!(rollback.priority, RecommendationPriority::Critical);
        assert_eq!(rollback.category, RecommendationCategory::Rollback);
        assert!(set
            .recommendations
            .iter()
            .any(|r| r.rule_id == "REC-ISOLATE-BLAST-RADIUS"));
    }

    #[test]
    fn test_3_low_confidence_triggers_investigation() {
        let target = res("db");
        let caller = res("api");
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let ar = AnswerRelationship::new(rel.clone(), RelationshipState::Unknown, Vec::new());

        let mut answer = base_answer(
            target.clone(),
            vec![ImpactedResource::with_details(caller, 1, "DIRECT", "d1")],
            Some(ChangeType::Scale),
            AnalysisCompleteness::degraded(vec!["Degraded".into()]),
        );
        answer.relationships = vec![ar];
        answer.diagnostics.push(Diagnostic {
            code: diagnostic_code::UNOBSERVED_TARGET.to_string(),
            severity: DiagnosticSeverity::Error,
            message: "Target not observed".to_string(),
            target: Some(target),
            referenced_resource: None,
            unresolved_endpoint: None,
            scope: None,
            supporting_evidence_ids: Vec::new(),
            relevance: DiagnosticRelevance::Target,
            completeness_impact: CompletenessStatus::Degraded,
            first_observed_at: None,
            last_observed_at: None,
        });

        let set = run_all(&answer);
        let inv = set
            .recommendations
            .iter()
            .find(|r| r.rule_id == "REC-INVESTIGATE-INCOMPLETE")
            .expect("expected investigation recommendation");
        assert_eq!(inv.priority, RecommendationPriority::Critical);
        assert_eq!(inv.category, RecommendationCategory::Investigation);
    }

    #[test]
    fn test_4_unknown_relationships_trigger_dependency_review() {
        let target = res("db");
        let caller = res("api");
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::DEPENDS_ON);
        let ar = AnswerRelationship::new(rel.clone(), RelationshipState::Unknown, Vec::new());
        let p = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(caller, 1, "DIRECT", "d1")],
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar.clone()];
        answer.paths = vec![p.clone()];
        answer.explanation_facts = vec![ExplanationFact::new(p, vec![ar], Vec::new())];

        let set = run_all(&answer);
        let dep = set
            .recommendations
            .iter()
            .find(|r| r.rule_id == "REC-DEP-REVIEW-UNKNOWN")
            .expect("expected dependency review");
        assert_eq!(dep.category, RecommendationCategory::DependencyReview);
        assert!(dep.uncertainty_note.is_some());
    }

    #[test]
    fn test_5_partial_analysis() {
        let answer = base_answer(
            res("svc"),
            Vec::new(),
            Some(ChangeType::Scale),
            AnalysisCompleteness::partial(vec!["Optional scope failed".into()]),
        );
        let set = run_all(&answer);
        assert!(set
            .recommendations
            .iter()
            .any(|r| r.rule_id == "REC-INVESTIGATE-INCOMPLETE"));
        assert!(!set
            .recommendations
            .iter()
            .any(|r| r.rule_id == "REC-NOOP-COMPLETE"));
    }

    #[test]
    fn test_6_degraded_analysis() {
        let answer = base_answer(
            res("svc"),
            Vec::new(),
            Some(ChangeType::Delete),
            AnalysisCompleteness::degraded(vec!["Target unobserved".into()]),
        );
        let set = run_all(&answer);
        let inv = set
            .recommendations
            .iter()
            .find(|r| r.rule_id == "REC-INVESTIGATE-INCOMPLETE")
            .unwrap();
        assert_eq!(inv.priority, RecommendationPriority::Critical);
    }

    #[test]
    fn test_7_direct_impacts() {
        let target = res("config");
        let consumer = res("worker");
        let ev = EvidenceId::new();
        let rel = Relationship::new(
            consumer.clone(),
            target.clone(),
            RelationshipKind::DEPENDS_ON,
        );
        let ar = AnswerRelationship::new(rel.clone(), RelationshipState::Supported, vec![ev]);
        let p = ImpactPath::new(vec![consumer.clone(), target.clone()], vec![rel]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(
                consumer.clone(),
                1,
                "DIRECT",
                "d1",
            )],
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar.clone()];
        answer.paths = vec![p.clone()];
        answer.evidence = vec![make_evidence(ev)];
        answer.explanation_facts = vec![ExplanationFact::new(p, vec![ar], vec![ev])];

        let set = run_all(&answer);
        let val = set
            .recommendations
            .iter()
            .find(|r| r.rule_id == "REC-VALIDATE-DIRECT")
            .expect("expected direct validation");
        assert_eq!(val.affected_components, vec![consumer]);
    }

    #[test]
    fn test_8_deep_propagation() {
        let target = res("db");
        let d1 = res("svc-1");
        let d2 = res("svc-2");
        let d3 = res("svc-3");
        let answer = base_answer(
            target,
            vec![
                ImpactedResource::with_details(d1, 1, "DIRECT", "d1"),
                ImpactedResource::with_details(d2.clone(), 2, "INDIRECT", "d2"),
                ImpactedResource::with_details(d3.clone(), 3, "INDIRECT", "d3"),
            ],
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );

        let set = run_all(&answer);
        let testing = set
            .recommendations
            .iter()
            .find(|r| r.rule_id == "REC-TEST-TRANSITIVE")
            .expect("expected transitive testing recommendation");
        assert_eq!(testing.category, RecommendationCategory::Testing);
        assert_eq!(testing.priority, RecommendationPriority::High);
        assert!(testing.affected_components.contains(&d2));
        assert!(testing.affected_components.contains(&d3));
    }

    #[test]
    fn test_9_multiple_propagation_paths() {
        let target = res("db");
        let caller = res("checkout");
        let ev1 = EvidenceId::new();
        let ev2 = EvidenceId::new();
        let r1 = Relationship::new(caller.clone(), target.clone(), RelationshipKind::READS_FROM);
        let r2 = Relationship::new(caller.clone(), target.clone(), RelationshipKind::WRITES_TO);
        let ar1 = AnswerRelationship::new(r1.clone(), RelationshipState::Supported, vec![ev1]);
        let ar2 = AnswerRelationship::new(r2.clone(), RelationshipState::Supported, vec![ev2]);
        let p1 = ImpactPath::new(vec![caller.clone(), target.clone()], vec![r1]);
        let p2 = ImpactPath::new(vec![caller.clone(), target.clone()], vec![r2]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(
                caller.clone(),
                1,
                "DIRECT",
                "d1",
            )],
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar1.clone(), ar2.clone()];
        answer.paths = vec![p1.clone(), p2.clone()];
        answer.evidence = vec![make_evidence(ev1), make_evidence(ev2)];
        answer.explanation_facts = vec![
            ExplanationFact::new(p1, vec![ar1], vec![ev1]),
            ExplanationFact::new(p2, vec![ar2], vec![ev2]),
        ];

        let set = run_all(&answer);
        let conv = set
            .recommendations
            .iter()
            .find(|r| r.rule_id == "REC-REVIEW-CONVERGENCE")
            .expect("expected convergence review");
        assert_eq!(conv.affected_components, vec![caller]);
    }

    #[test]
    fn test_10_missing_evidence_triggers_refresh() {
        let target = res("db");
        let caller = res("api");
        let missing_ev = EvidenceId::new();
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let ar =
            AnswerRelationship::new(rel.clone(), RelationshipState::Supported, vec![missing_ev]);
        let p = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(caller, 1, "DIRECT", "d1")],
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar.clone()];
        answer.paths = vec![p.clone()];
        answer.explanation_facts = vec![ExplanationFact::new(p, vec![ar], vec![missing_ev])];

        let set = run_all(&answer);
        assert!(set
            .recommendations
            .iter()
            .any(|r| r.rule_id == "REC-EVIDENCE-REFRESH"));
    }

    #[test]
    fn test_11_delete_and_replace_change_behavior() {
        let target = res("cache");
        let caller = res("api");

        let delete_ans = base_answer(
            target.clone(),
            vec![ImpactedResource::with_details(
                caller.clone(),
                1,
                "DIRECT",
                "d1",
            )],
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );
        let del_set = run_all(&delete_ans);
        assert!(del_set
            .recommendations
            .iter()
            .any(|r| r.rule_id == "REC-CHANGE-DELETE-CONSUMERS"));

        let replace_ans = base_answer(
            target,
            vec![ImpactedResource::with_details(caller, 1, "DIRECT", "d1")],
            Some(ChangeType::Replace),
            AnalysisCompleteness::complete(),
        );
        let rep_set = run_all(&replace_ans);
        assert!(rep_set
            .recommendations
            .iter()
            .any(|r| r.rule_id == "REC-CHANGE-REPLACE-ROLLOVER"));
    }

    #[test]
    fn test_12_deterministic_output_ordering() {
        let answer = base_answer(
            res("db"),
            vec![
                ImpactedResource::with_details(res("z-svc"), 1, "DIRECT", "d1"),
                ImpactedResource::with_details(res("a-svc"), 2, "INDIRECT", "d2"),
            ],
            Some(ChangeType::Delete),
            AnalysisCompleteness::partial(vec!["Partial".into()]),
        );

        let s1 = run_all(&answer);
        let s2 = run_all(&answer);
        assert_eq!(s1, s2);

        // Priorities must be non-increasing
        for pair in s1.recommendations.windows(2) {
            assert!(pair[0].priority >= pair[1].priority);
        }
    }

    #[test]
    fn test_13_recommendation_deduplication() {
        let answer = base_answer(
            res("db"),
            vec![
                ImpactedResource::with_details(res("a"), 1, "DIRECT", "d1"),
                ImpactedResource::with_details(res("b"), 1, "DIRECT", "d1"),
                ImpactedResource::with_details(res("c"), 1, "DIRECT", "d1"),
                ImpactedResource::with_details(res("d"), 2, "INDIRECT", "d2"),
                ImpactedResource::with_details(res("e"), 2, "INDIRECT", "d2"),
            ],
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );

        let set = run_all(&answer);
        let mut unique_ids = HashSet::new();
        for rec in &set.recommendations {
            assert!(
                unique_ids.insert(&rec.rule_id),
                "duplicate rule_id {}",
                rec.rule_id
            );
        }
    }

    #[test]
    fn test_14_never_invents_affected_components_or_facts() {
        let target = res("real-target");
        let real_dep = res("real-dep");
        let answer = base_answer(
            target.clone(),
            vec![ImpactedResource::with_details(
                real_dep.clone(),
                1,
                "DIRECT",
                "d1",
            )],
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );

        let set = run_all(&answer);
        let allowed: HashSet<ResourceIdentity> = [target, real_dep].into_iter().collect();
        for rec in &set.recommendations {
            for comp in &rec.affected_components {
                assert!(
                    allowed.contains(comp),
                    "unexpected fabricated component: {:?}",
                    comp
                );
            }
            assert!(!rec.action.contains("will definitely break"));
            assert!(!rec.action.contains("probability"));
        }
    }
}

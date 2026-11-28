//! WhatBreaks Deterministic Confidence Engine
//!
//! Evaluates an authoritative [`ImpactAnswer`] to assess **how well-supported
//! the impact analysis is by available evidence and observation coverage**,
//! producing a deterministic confidence score (`0..=100`) and tier (`LOW`,
//! `MEDIUM`, `HIGH`).
//!
//! # Design Principles
//!
//! - **Orthogonal to Risk**: Confidence measures *evidential support and
//!   completeness*, never the danger or blast-radius severity of a change.
//!   It never inspects or depends on [`crate::risk`].
//! - **Independent of Impact Scale**: A larger number of impacted components
//!   never automatically increases or decreases confidence.
//! - **Not Statistical Confidence**: Scores are deterministic rule-based
//!   assessments of evidence coverage, relationship state confirmation,
//!   path-evidence consistency, and diagnostic findings.
//! - **No Wall-Clock or Randomness**: 100% reproducible for identical inputs.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::answer::ImpactAnswer;
use crate::diagnostic::{CompletenessStatus, DiagnosticRelevance, DiagnosticSeverity};
use crate::evidence::EvidenceId;
use crate::history::RelationshipState;
use crate::resource::ResourceIdentity;

// ---------------------------------------------------------------------------
// ConfidenceLevel & Thresholds
// ---------------------------------------------------------------------------

/// Discrete confidence tier mapped from a 0–100 numeric score.
///
/// Thresholds:
/// - `0..=39`: [`ConfidenceLevel::Low`]
/// - `40..=74`: [`ConfidenceLevel::Medium`]
/// - `75..=100`: [`ConfidenceLevel::High`]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConfidenceLevel {
    Low,
    Medium,
    High,
}

impl ConfidenceLevel {
    /// Map a numeric score (`0..=100`) to its corresponding [`ConfidenceLevel`].
    pub fn from_score(score: u8) -> Self {
        match score {
            0..=39 => Self::Low,
            40..=74 => Self::Medium,
            _ => Self::High,
        }
    }

    /// Return the canonical uppercase string representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "LOW",
            Self::Medium => "MEDIUM",
            Self::High => "HIGH",
        }
    }

    /// Sort rank used by `Ord` (`Low < Medium < High`).
    pub const fn rank(self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
        }
    }
}

impl PartialOrd for ConfidenceLevel {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ConfidenceLevel {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl fmt::Display for ConfidenceLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

// ---------------------------------------------------------------------------
// ConfidenceFactor
// ---------------------------------------------------------------------------

/// A single transparent, rule-backed contribution or penalty to a confidence score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfidenceFactor {
    /// Stable rule identifier (e.g. `C-COMP-COMPLETE`, `C-REL-UNKNOWN`).
    pub rule_id: String,
    /// Signed point contribution (positive) or penalty (negative).
    pub delta: i16,
    /// Human-readable explanation of why this rule applied.
    pub description: String,
}

impl ConfidenceFactor {
    /// Construct a new [`ConfidenceFactor`].
    pub fn new(rule_id: impl Into<String>, delta: i16, description: impl Into<String>) -> Self {
        Self {
            rule_id: rule_id.into(),
            delta,
            description: description.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// AnalysisConfidence
// ---------------------------------------------------------------------------

/// Complete confidence assessment for an [`ImpactAnswer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisConfidence {
    /// Target resource that was analyzed.
    pub target: ResourceIdentity,
    /// Clamped numeric confidence score (`0..=100`).
    pub score: u8,
    /// Discrete confidence tier derived from `score`.
    pub level: ConfidenceLevel,
    /// Concise human-readable summary of the confidence assessment.
    pub summary: String,
    /// Ordered list of rule factors explaining contributions and penalties.
    pub factors: Vec<ConfidenceFactor>,
}

// ---------------------------------------------------------------------------
// ConfidenceEngine
// ---------------------------------------------------------------------------

/// Stateless, deterministic confidence assessment engine operating on [`ImpactAnswer`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ConfidenceEngine;

impl ConfidenceEngine {
    /// Evaluate evidential confidence for an [`ImpactAnswer`].
    pub fn evaluate(answer: &ImpactAnswer) -> AnalysisConfidence {
        let mut total: i32 = 0;
        let mut factors: Vec<ConfidenceFactor> = Vec::new();

        // 1. Analysis completeness baseline
        let (comp_rule, comp_delta, comp_desc) = match answer.completeness.status {
            CompletenessStatus::Complete => (
                "C-COMP-COMPLETE",
                70,
                "Analysis completeness is COMPLETE; target and blast-radius scopes are fully observed",
            ),
            CompletenessStatus::Partial => (
                "C-COMP-PARTIAL",
                45,
                "Analysis completeness is PARTIAL; some references or optional scopes are unresolved",
            ),
            CompletenessStatus::Degraded => (
                "C-COMP-DEGRADED",
                20,
                "Analysis completeness is DEGRADED; critical target or scope observations are missing",
            ),
        };
        total += i32::from(comp_delta);
        factors.push(ConfidenceFactor::new(comp_rule, comp_delta, comp_desc));

        // Build evidence lookup set for consistency checks
        let known_evidence_ids: HashSet<EvidenceId> =
            answer.evidence.iter().map(|ev| ev.id).collect();

        // 2. Relationship evidence coverage & state confirmation
        if answer.relationships.is_empty() {
            if answer.impacted_resources.is_empty() {
                if answer.completeness.status == CompletenessStatus::Complete {
                    let delta = 20i16;
                    total += i32::from(delta);
                    factors.push(ConfidenceFactor::new(
                        "C-EV-EMPTY-COMPLETE",
                        delta,
                        "No impacted relationships under COMPLETE observation coverage",
                    ));
                } else {
                    factors.push(ConfidenceFactor::new(
                        "C-EV-EMPTY-INCOMPLETE",
                        0,
                        "No impacted relationships observed, but coverage is incomplete; zero impact is unconfirmed",
                    ));
                }
            } else {
                let delta = -15i16;
                total += i32::from(delta);
                factors.push(ConfidenceFactor::new(
                    "C-REL-MISSING",
                    delta,
                    "Impacted resources were reported without supporting relationship records",
                ));
            }
        } else {
            let total_rels = answer.relationships.len();
            let supported_count = answer
                .relationships
                .iter()
                .filter(|r| {
                    r.state == RelationshipState::Supported
                        && !r.evidence_ids.is_empty()
                        && r.evidence_ids
                            .iter()
                            .any(|id| known_evidence_ids.contains(id))
                })
                .count();
            let unknown_count = answer
                .relationships
                .iter()
                .filter(|r| r.state == RelationshipState::Unknown)
                .count();

            if supported_count > 0 {
                let pts = ((supported_count * 20) / total_rels) as i16;
                if pts > 0 {
                    total += i32::from(pts);
                    factors.push(ConfidenceFactor::new(
                        "C-REL-COVERAGE",
                        pts,
                        format!(
                            "{supported_count} of {total_rels} analyzed relationships are backed by recorded evidence"
                        ),
                    ));
                }
            } else {
                factors.push(ConfidenceFactor::new(
                    "C-REL-NO-EVIDENCE",
                    0,
                    "None of the analyzed relationships have resolvable supporting evidence",
                ));
            }

            if unknown_count > 0 {
                let penalty = (((unknown_count * 20) / total_rels).max(5)) as i16;
                total -= i32::from(penalty);
                factors.push(ConfidenceFactor::new(
                    "C-REL-UNKNOWN",
                    -penalty,
                    format!(
                        "{unknown_count} of {total_rels} analyzed relationships have Unknown operational state"
                    ),
                ));
            }
        }

        // 3. Path-to-evidence consistency
        if !answer.explanation_facts.is_empty() {
            let total_facts = answer.explanation_facts.len();
            let backed_facts = answer
                .explanation_facts
                .iter()
                .filter(|fact| {
                    !fact.evidence_ids.is_empty()
                        && fact
                            .evidence_ids
                            .iter()
                            .all(|id| known_evidence_ids.contains(id))
                })
                .count();

            if backed_facts == total_facts {
                let delta = 10i16;
                total += i32::from(delta);
                factors.push(ConfidenceFactor::new(
                    "C-FACT-CONSISTENT",
                    delta,
                    format!("All {total_facts} explanation paths are backed by resolvable evidence records"),
                ));
            } else if backed_facts > 0 {
                let delta = 5i16;
                total += i32::from(delta);
                factors.push(ConfidenceFactor::new(
                    "C-FACT-PARTIAL",
                    delta,
                    format!(
                        "{backed_facts} of {total_facts} explanation paths are backed by resolvable evidence records"
                    ),
                ));
            } else {
                let delta = -10i16;
                total += i32::from(delta);
                factors.push(ConfidenceFactor::new(
                    "C-FACT-UNBACKED",
                    delta,
                    "Explanation paths lack resolvable supporting evidence records",
                ));
            }
        } else if !answer.impacted_resources.is_empty() {
            let delta = -10i16;
            total += i32::from(delta);
            factors.push(ConfidenceFactor::new(
                "C-FACT-MISSING",
                delta,
                "Impacted resources lack structured explanation facts",
            ));
        }

        // 4. Relevant diagnostics penalties (Target and BlastRadius only; Workspace diagnostics do not penalize)
        let mut error_diags = 0usize;
        let mut warn_diags = 0usize;
        for diag in &answer.diagnostics {
            if matches!(
                diag.relevance,
                DiagnosticRelevance::Target | DiagnosticRelevance::BlastRadius
            ) {
                match diag.severity {
                    DiagnosticSeverity::Error => error_diags += 1,
                    DiagnosticSeverity::Warning => warn_diags += 1,
                    DiagnosticSeverity::Info => {}
                }
            }
        }

        if error_diags > 0 {
            let penalty = (error_diags * 10).min(20) as i16;
            total -= i32::from(penalty);
            factors.push(ConfidenceFactor::new(
                "C-DIAG-ERROR",
                -penalty,
                format!(
                    "{error_diags} error-severity diagnostic(s) directly affect the target or blast radius"
                ),
            ));
        }

        if warn_diags > 0 {
            let penalty = (warn_diags * 5).min(10) as i16;
            total -= i32::from(penalty);
            factors.push(ConfidenceFactor::new(
                "C-DIAG-WARN",
                -penalty,
                format!(
                    "{warn_diags} warning-severity diagnostic(s) affect the target or blast radius"
                ),
            ));
        }

        let score = total.clamp(0, 100) as u8;
        let level = ConfidenceLevel::from_score(score);
        let summary = match level {
            ConfidenceLevel::High => format!(
                "High confidence ({score}/100): analysis is well-supported by recorded evidence and complete observation coverage."
            ),
            ConfidenceLevel::Medium => format!(
                "Medium confidence ({score}/100): analysis is usable but limited by partial coverage, unknown relationship states, or diagnostic warnings."
            ),
            ConfidenceLevel::Low => format!(
                "Low confidence ({score}/100): analysis has significant evidence gaps, degraded coverage, or error diagnostics."
            ),
        };

        AnalysisConfidence {
            target: answer.target.clone(),
            score,
            level,
            summary,
            factors,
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
    use crate::diagnostic::{diagnostic_code, AnalysisCompleteness, Diagnostic};
    use crate::evidence::{CollectorId, EvidenceSource, ObservationType};
    use crate::impact::ImpactedResource;
    use crate::relationship::{Relationship, RelationshipKind};
    use crate::resource::{Provider, ResourceKind};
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

    fn make_diag(
        code: &str,
        severity: DiagnosticSeverity,
        relevance: DiagnosticRelevance,
    ) -> Diagnostic {
        Diagnostic {
            code: code.to_string(),
            severity,
            message: format!("Diagnostic {code}"),
            target: Some(res("target")),
            referenced_resource: None,
            unresolved_endpoint: None,
            scope: None,
            supporting_evidence_ids: Vec::new(),
            relevance,
            completeness_impact: CompletenessStatus::Partial,
            first_observed_at: None,
            last_observed_at: None,
        }
    }

    fn base_answer(
        target: ResourceIdentity,
        impacted: Vec<ImpactedResource>,
        completeness: AnalysisCompleteness,
    ) -> ImpactAnswer {
        let direct = impacted.iter().filter(|i| i.depth == 1).count();
        let indirect = impacted.iter().filter(|i| i.depth > 1).count();
        let max_depth = impacted.iter().map(|i| i.depth).max().unwrap_or(0);
        ImpactAnswer::new(
            target,
            ImpactSummary::new(impacted.len(), direct, indirect, max_depth),
            impacted,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            None,
            completeness,
            Vec::new(),
        )
    }

    #[test]
    fn test_1_complete_analysis_with_strong_evidence() {
        let target = res("db");
        let caller = res("api");
        let ev_id = EvidenceId::new();
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let ans_rel =
            AnswerRelationship::new(rel.clone(), RelationshipState::Supported, vec![ev_id]);
        let path = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);
        let fact = ExplanationFact::new(path.clone(), vec![ans_rel.clone()], vec![ev_id]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(
                caller, 1, "DIRECT", "Caller",
            )],
            AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ans_rel];
        answer.paths = vec![path];
        answer.evidence = vec![make_evidence(ev_id)];
        answer.explanation_facts = vec![fact];

        let conf = ConfidenceEngine::evaluate(&answer);
        // 70 (Complete) + 20 (100% rel coverage) + 10 (consistent facts) = 100
        assert_eq!(conf.score, 100);
        assert_eq!(conf.level, ConfidenceLevel::High);
        assert!(conf.factors.iter().any(|f| f.rule_id == "C-COMP-COMPLETE"));
        assert!(conf.factors.iter().any(|f| f.rule_id == "C-REL-COVERAGE"));
        assert!(conf
            .factors
            .iter()
            .any(|f| f.rule_id == "C-FACT-CONSISTENT"));
    }

    #[test]
    fn test_2_partial_analysis() {
        let target = res("db");
        let caller = res("api");
        let ev_id = EvidenceId::new();
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let ans_rel =
            AnswerRelationship::new(rel.clone(), RelationshipState::Supported, vec![ev_id]);
        let path = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);
        let fact = ExplanationFact::new(path.clone(), vec![ans_rel.clone()], vec![ev_id]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(
                caller, 1, "DIRECT", "Caller",
            )],
            AnalysisCompleteness::partial(vec!["Optional scope failed".into()]),
        );
        answer.relationships = vec![ans_rel];
        answer.paths = vec![path];
        answer.evidence = vec![make_evidence(ev_id)];
        answer.explanation_facts = vec![fact];
        answer.diagnostics = vec![make_diag(
            diagnostic_code::UNRESOLVED_REFERENCE,
            DiagnosticSeverity::Warning,
            DiagnosticRelevance::BlastRadius,
        )];

        let conf = ConfidenceEngine::evaluate(&answer);
        // 45 (Partial) + 20 (Rel coverage) + 10 (Facts) - 5 (Warn diag) = 70
        assert_eq!(conf.score, 70);
        assert_eq!(conf.level, ConfidenceLevel::Medium);
    }

    #[test]
    fn test_3_degraded_analysis() {
        let mut answer = base_answer(
            res("missing-target"),
            Vec::new(),
            AnalysisCompleteness::degraded(vec!["Target unobserved".into()]),
        );
        answer.diagnostics = vec![make_diag(
            diagnostic_code::UNOBSERVED_TARGET,
            DiagnosticSeverity::Error,
            DiagnosticRelevance::Target,
        )];

        let conf = ConfidenceEngine::evaluate(&answer);
        // 20 (Degraded) + 0 (Empty incomplete) - 10 (Error diag) = 10
        assert_eq!(conf.score, 10);
        assert_eq!(conf.level, ConfidenceLevel::Low);
        assert!(conf.factors.iter().any(|f| f.rule_id == "C-COMP-DEGRADED"));
        assert!(conf.factors.iter().any(|f| f.rule_id == "C-DIAG-ERROR"));
    }

    #[test]
    fn test_4_missing_evidence() {
        let target = res("db");
        let caller = res("api");
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        // Supported relationship referencing an EvidenceId that is NOT present in answer.evidence
        let missing_id = EvidenceId::new();
        let ans_rel =
            AnswerRelationship::new(rel.clone(), RelationshipState::Supported, vec![missing_id]);
        let path = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);
        let fact = ExplanationFact::new(path.clone(), vec![ans_rel.clone()], vec![missing_id]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(
                caller, 1, "DIRECT", "Caller",
            )],
            AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ans_rel];
        answer.paths = vec![path];
        answer.explanation_facts = vec![fact];

        let conf = ConfidenceEngine::evaluate(&answer);
        // 70 (Complete) + 0 (no resolvable rel evidence) - 10 (unbacked facts) = 60
        assert_eq!(conf.score, 60);
        assert_eq!(conf.level, ConfidenceLevel::Medium);
        assert!(conf
            .factors
            .iter()
            .any(|f| f.rule_id == "C-REL-NO-EVIDENCE"));
        assert!(conf.factors.iter().any(|f| f.rule_id == "C-FACT-UNBACKED"));
    }

    #[test]
    fn test_5_unknown_relationship_state() {
        let target = res("db");
        let caller = res("api");
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let ans_rel = AnswerRelationship::new(rel.clone(), RelationshipState::Unknown, Vec::new());
        let path = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);
        let fact = ExplanationFact::new(path.clone(), vec![ans_rel.clone()], Vec::new());

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(
                caller, 1, "DIRECT", "Caller",
            )],
            AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ans_rel];
        answer.paths = vec![path];
        answer.explanation_facts = vec![fact];

        let conf = ConfidenceEngine::evaluate(&answer);
        // 70 (Complete) + 0 (no evidence) - 20 (100% unknown rels) - 10 (unbacked facts) = 40
        assert_eq!(conf.score, 40);
        assert_eq!(conf.level, ConfidenceLevel::Medium);
        assert!(conf.factors.iter().any(|f| f.rule_id == "C-REL-UNKNOWN"));
    }

    #[test]
    fn test_6_relevant_vs_unrelated_diagnostics() {
        let mut answer_with_ws_diag =
            base_answer(res("svc"), Vec::new(), AnalysisCompleteness::complete());
        answer_with_ws_diag.diagnostics = vec![make_diag(
            diagnostic_code::INCOMPLETE_SCOPE,
            DiagnosticSeverity::Error,
            DiagnosticRelevance::Workspace,
        )];

        let mut answer_with_target_diag =
            base_answer(res("svc"), Vec::new(), AnalysisCompleteness::complete());
        answer_with_target_diag.diagnostics = vec![make_diag(
            diagnostic_code::UNMAPPED_CONNECTION,
            DiagnosticSeverity::Error,
            DiagnosticRelevance::Target,
        )];

        let conf_ws = ConfidenceEngine::evaluate(&answer_with_ws_diag);
        let conf_target = ConfidenceEngine::evaluate(&answer_with_target_diag);

        // Workspace diagnostic should not penalize local confidence
        assert_eq!(conf_ws.score, 90);
        assert_eq!(conf_target.score, 80);
    }

    #[test]
    fn test_7_empty_impact_analysis() {
        let complete_empty = base_answer(
            res("isolated-svc"),
            Vec::new(),
            AnalysisCompleteness::complete(),
        );
        let conf_complete = ConfidenceEngine::evaluate(&complete_empty);
        assert_eq!(conf_complete.score, 90);
        assert_eq!(conf_complete.level, ConfidenceLevel::High);

        let partial_empty = base_answer(
            res("isolated-svc"),
            Vec::new(),
            AnalysisCompleteness::partial(vec!["Scope skipped".into()]),
        );
        let conf_partial = ConfidenceEngine::evaluate(&partial_empty);
        assert_eq!(conf_partial.score, 45);
        assert_eq!(conf_partial.level, ConfidenceLevel::Medium);
    }

    #[test]
    fn test_8_evidence_rich_vs_evidence_poor_same_topology() {
        let target = res("core");
        let c1 = res("c1");
        let c2 = res("c2");
        let r1 = Relationship::new(c1.clone(), target.clone(), RelationshipKind::CALLS);
        let r2 = Relationship::new(c2.clone(), target.clone(), RelationshipKind::DEPENDS_ON);
        let ev1 = EvidenceId::new();
        let ev2 = EvidenceId::new();

        let mut rich = base_answer(
            target.clone(),
            vec![
                ImpactedResource::with_details(c1.clone(), 1, "DIRECT", "d1"),
                ImpactedResource::with_details(c2.clone(), 1, "DIRECT", "d1"),
            ],
            AnalysisCompleteness::complete(),
        );
        rich.relationships = vec![
            AnswerRelationship::new(r1.clone(), RelationshipState::Supported, vec![ev1]),
            AnswerRelationship::new(r2.clone(), RelationshipState::Supported, vec![ev2]),
        ];
        rich.evidence = vec![make_evidence(ev1), make_evidence(ev2)];
        rich.explanation_facts = vec![
            ExplanationFact::new(
                ImpactPath::new(vec![c1.clone(), target.clone()], vec![r1.clone()]),
                vec![rich.relationships[0].clone()],
                vec![ev1],
            ),
            ExplanationFact::new(
                ImpactPath::new(vec![c2.clone(), target.clone()], vec![r2.clone()]),
                vec![rich.relationships[1].clone()],
                vec![ev2],
            ),
        ];

        let mut poor = base_answer(
            target.clone(),
            vec![
                ImpactedResource::with_details(c1.clone(), 1, "DIRECT", "d1"),
                ImpactedResource::with_details(c2.clone(), 1, "DIRECT", "d1"),
            ],
            AnalysisCompleteness::complete(),
        );
        poor.relationships = vec![
            AnswerRelationship::new(r1.clone(), RelationshipState::Unknown, Vec::new()),
            AnswerRelationship::new(r2.clone(), RelationshipState::Unknown, Vec::new()),
        ];
        poor.explanation_facts = vec![
            ExplanationFact::new(
                ImpactPath::new(vec![c1, target.clone()], vec![r1]),
                vec![poor.relationships[0].clone()],
                Vec::new(),
            ),
            ExplanationFact::new(
                ImpactPath::new(vec![c2, target], vec![r2]),
                vec![poor.relationships[1].clone()],
                Vec::new(),
            ),
        ];

        let rich_conf = ConfidenceEngine::evaluate(&rich);
        let poor_conf = ConfidenceEngine::evaluate(&poor);
        assert_eq!(rich_conf.score, 100);
        assert_eq!(poor_conf.score, 40);
        assert!(rich_conf.score > poor_conf.score);
    }

    #[test]
    fn test_9_score_boundaries() {
        assert_eq!(ConfidenceLevel::from_score(0), ConfidenceLevel::Low);
        assert_eq!(ConfidenceLevel::from_score(39), ConfidenceLevel::Low);
        assert_eq!(ConfidenceLevel::from_score(40), ConfidenceLevel::Medium);
        assert_eq!(ConfidenceLevel::from_score(74), ConfidenceLevel::Medium);
        assert_eq!(ConfidenceLevel::from_score(75), ConfidenceLevel::High);
        assert_eq!(ConfidenceLevel::from_score(100), ConfidenceLevel::High);
    }

    #[test]
    fn test_10_score_clamping_at_0() {
        let target = res("broken");
        let caller = res("caller");
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let ans_rel = AnswerRelationship::new(rel, RelationshipState::Unknown, Vec::new());

        let mut worst = base_answer(
            target,
            vec![ImpactedResource::with_details(caller, 1, "DIRECT", "d1")],
            AnalysisCompleteness::degraded(vec!["Degraded".into()]),
        );
        worst.relationships = vec![ans_rel];
        worst.diagnostics = vec![
            make_diag("E1", DiagnosticSeverity::Error, DiagnosticRelevance::Target),
            make_diag(
                "E2",
                DiagnosticSeverity::Error,
                DiagnosticRelevance::BlastRadius,
            ),
            make_diag(
                "W1",
                DiagnosticSeverity::Warning,
                DiagnosticRelevance::BlastRadius,
            ),
            make_diag(
                "W2",
                DiagnosticSeverity::Warning,
                DiagnosticRelevance::Target,
            ),
        ];

        let conf = ConfidenceEngine::evaluate(&worst);
        // 20 (Degraded) - 20 (Unknown rels) - 10 (Missing facts) - 20 (Errors) - 10 (Warns) = -40 -> 0
        assert_eq!(conf.score, 0);
        assert_eq!(conf.level, ConfidenceLevel::Low);
    }

    #[test]
    fn test_11_determinism() {
        let answer = base_answer(
            res("target"),
            Vec::new(),
            AnalysisCompleteness::partial(vec!["Partial".into()]),
        );
        let c1 = ConfidenceEngine::evaluate(&answer);
        let c2 = ConfidenceEngine::evaluate(&answer);
        assert_eq!(c1, c2);
    }

    #[test]
    fn test_12_independence_from_impact_count_and_risk() {
        // Increasing impacted_count with identical evidence ratio should not reduce confidence
        let ev1 = EvidenceId::new();
        let target = res("t");
        let c1 = res("c1");
        let r1 = Relationship::new(c1.clone(), target.clone(), RelationshipKind::CALLS);
        let ar1 = AnswerRelationship::new(r1.clone(), RelationshipState::Supported, vec![ev1]);

        let mut small = base_answer(
            target.clone(),
            vec![ImpactedResource::with_details(
                c1.clone(),
                1,
                "DIRECT",
                "d1",
            )],
            AnalysisCompleteness::complete(),
        );
        small.relationships = vec![ar1.clone()];
        small.evidence = vec![make_evidence(ev1)];
        small.explanation_facts = vec![ExplanationFact::new(
            ImpactPath::new(vec![c1, target.clone()], vec![r1]),
            vec![ar1],
            vec![ev1],
        )];

        let mut large = base_answer(
            target.clone(),
            (0..10)
                .map(|i| ImpactedResource::with_details(res(&format!("c-{i}")), 1, "DIRECT", "d1"))
                .collect(),
            AnalysisCompleteness::complete(),
        );
        for i in 0..10 {
            let ev = EvidenceId::new();
            let node = res(&format!("c-{i}"));
            let rel = Relationship::new(node.clone(), target.clone(), RelationshipKind::CALLS);
            let ar = AnswerRelationship::new(rel.clone(), RelationshipState::Supported, vec![ev]);
            large.relationships.push(ar.clone());
            large.evidence.push(make_evidence(ev));
            large.explanation_facts.push(ExplanationFact::new(
                ImpactPath::new(vec![node, target.clone()], vec![rel]),
                vec![ar],
                vec![ev],
            ));
        }

        assert_eq!(
            ConfidenceEngine::evaluate(&small).score,
            ConfidenceEngine::evaluate(&large).score
        );
    }
}

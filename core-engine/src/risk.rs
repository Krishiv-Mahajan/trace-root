//! WhatBreaks Deterministic Risk Classification Engine
//!
//! Evaluates an authoritative [`ImpactAnswer`] to produce deterministic,
//! transparent, rule-based structural risk scores (0–100) and risk levels
//! (`LOW`, `MEDIUM`, `HIGH`, `CRITICAL`) for each impacted component and for
//! the overall blast radius.
//!
//! # Design Principles
//!
//! - **Not a Failure Probability**: Risk scores represent structural exposure
//!   and operational severity based on topology, hop distance, change type,
//!   and analysis completeness. They must never be interpreted as statistical
//!   probabilities of failure.
//! - **Authoritative Impact Consumption**: Consumes [`ImpactAnswer`] as the
//!   single source of truth for affected components and paths. Never performs
//!   independent graph traversal or propagation.
//! - **Neutral Dependency Fallback**: Dependency criticality semantics
//!   (`Hard` / `Soft` / `Unknown`) are not yet present on [`Relationship`] in
//!   this version of the engine. This module applies neutral structural
//!   scoring and records an explicit factor noting that dependency
//!   classification is unavailable.
//! - **No Wall-Clock or Randomness**: 100% deterministic; identical inputs
//!   always produce identical scores, factors, and ordering.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::answer::ImpactAnswer;
use crate::diagnostic::CompletenessStatus;
use crate::history::RelationshipState;
use crate::impact::{ChangeType, ImpactedResource};
use crate::resource::ResourceIdentity;

// ---------------------------------------------------------------------------
// RiskLevel & Thresholds
// ---------------------------------------------------------------------------

/// Discrete risk severity tier mapped from a 0–100 numeric risk score.
///
/// Thresholds:
/// - `0..=24`: [`RiskLevel::Low`]
/// - `25..=49`: [`RiskLevel::Medium`]
/// - `50..=74`: [`RiskLevel::High`]
/// - `75..=100`: [`RiskLevel::Critical`]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

impl RiskLevel {
    /// Map a numeric score (0–100) to its corresponding [`RiskLevel`].
    pub fn from_score(score: u8) -> Self {
        match score {
            0..=24 => Self::Low,
            25..=49 => Self::Medium,
            50..=74 => Self::High,
            _ => Self::Critical,
        }
    }

    /// Return the canonical uppercase string representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "LOW",
            Self::Medium => "MEDIUM",
            Self::High => "HIGH",
            Self::Critical => "CRITICAL",
        }
    }

    /// Sort rank used by `Ord` (`Low < Medium < High < Critical`).
    pub const fn rank(self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
            Self::Critical => 3,
        }
    }
}

impl PartialOrd for RiskLevel {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RiskLevel {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl fmt::Display for RiskLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

// ---------------------------------------------------------------------------
// RiskFactor
// ---------------------------------------------------------------------------

/// A single transparent, rule-backed contribution to a risk score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiskFactor {
    /// Stable rule identifier (e.g. `R-EXP-DIRECT`, `R-CHG-DELETE`).
    pub rule_id: String,
    /// Numeric points contributed by this rule.
    pub points: u8,
    /// Human-readable explanation of why this rule applied.
    pub description: String,
}

impl RiskFactor {
    /// Construct a new [`RiskFactor`].
    pub fn new(
        rule_id: impl Into<String>,
        points: u8,
        description: impl Into<String>,
    ) -> Self {
        Self {
            rule_id: rule_id.into(),
            points,
            description: description.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// ComponentRisk
// ---------------------------------------------------------------------------

/// Risk assessment for a single impacted resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentRisk {
    /// Identity of the impacted resource.
    pub resource: ResourceIdentity,
    /// Minimum hop depth from the target resource (`>= 1`).
    pub depth: usize,
    /// Impact classification (`"DIRECT"` or `"INDIRECT"`).
    pub impact_type: String,
    /// Clamped numeric exposure/severity score (`0..=100`).
    pub score: u8,
    /// Discrete risk tier derived from `score`.
    pub level: RiskLevel,
    /// Ordered list of rule factors explaining how `score` was derived.
    pub factors: Vec<RiskFactor>,
}

// ---------------------------------------------------------------------------
// BlastRadiusRisk
// ---------------------------------------------------------------------------

/// Aggregate risk assessment for an entire [`ImpactAnswer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlastRadiusRisk {
    /// Target resource that was evaluated.
    pub target: ResourceIdentity,
    /// Overall blast-radius risk score (`0..=100`).
    pub score: u8,
    /// Discrete overall risk tier derived from `score`.
    pub level: RiskLevel,
    /// Factors explaining how the overall score was aggregated.
    pub summary_factors: Vec<RiskFactor>,
    /// Per-component risk assessments, ordered deterministically by score descending,
    /// then depth ascending, then canonical resource identity ascending.
    pub components: Vec<ComponentRisk>,
}

// ---------------------------------------------------------------------------
// Canonical Sorting Helper
// ---------------------------------------------------------------------------

#[inline]
fn resource_key(id: &ResourceIdentity) -> (&str, &str, &str) {
    (
        id.provider.as_str(),
        id.resource_type.as_str(),
        &id.provider_id,
    )
}

// ---------------------------------------------------------------------------
// RiskEngine
// ---------------------------------------------------------------------------

/// Stateless, deterministic risk classification engine operating on [`ImpactAnswer`].
#[derive(Debug, Clone, Copy, Default)]
pub struct RiskEngine;

impl RiskEngine {
    /// Evaluate component-level and overall blast-radius risk for an [`ImpactAnswer`].
    pub fn evaluate(answer: &ImpactAnswer) -> BlastRadiusRisk {
        let change_type = answer.change_assessment.as_ref().map(|ca| ca.change_type);

        let mut components: Vec<ComponentRisk> = answer
            .impacted_resources
            .iter()
            .map(|ir| Self::evaluate_component(ir, change_type, answer))
            .collect();

        // Deterministic ordering: highest risk first, then shallowest depth, then canonical identity.
        components.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.depth.cmp(&b.depth))
                .then_with(|| resource_key(&a.resource).cmp(&resource_key(&b.resource)))
        });

        let (score, summary_factors) = Self::evaluate_overall(answer, &components);
        let level = RiskLevel::from_score(score);

        BlastRadiusRisk {
            target: answer.target.clone(),
            score,
            level,
            summary_factors,
            components,
        }
    }

    /// Evaluate risk for a single [`ImpactedResource`].
    fn evaluate_component(
        ir: &ImpactedResource,
        change_type: Option<ChangeType>,
        answer: &ImpactAnswer,
    ) -> ComponentRisk {
        let mut total: u16 = 0;
        let mut factors: Vec<RiskFactor> = Vec::new();

        // 1. Exposure / Hop Depth
        let (exp_rule, exp_pts, exp_desc) = match ir.depth {
            1 => (
                "R-EXP-DIRECT",
                40,
                "Direct dependency exposure at hop depth 1".to_string(),
            ),
            2 => (
                "R-EXP-INDIRECT-D2",
                25,
                "Indirect dependency exposure at hop depth 2".to_string(),
            ),
            3 => (
                "R-EXP-INDIRECT-D3",
                15,
                "Indirect dependency exposure at hop depth 3".to_string(),
            ),
            d => (
                "R-EXP-INDIRECT-DEEP",
                10,
                format!("Deep transitive dependency exposure at hop depth {d}"),
            ),
        };
        total += u16::from(exp_pts);
        factors.push(RiskFactor::new(exp_rule, exp_pts, exp_desc));

        // 2. Change Operation Severity
        let (chg_rule, chg_pts, chg_desc) = match change_type {
            Some(ChangeType::Delete) => (
                "R-CHG-DELETE",
                25,
                "Target deletion or permanent decommissioning removes availability".to_string(),
            ),
            Some(ChangeType::Replace) => (
                "R-CHG-REPLACE",
                15,
                "Target replacement introduces transient rollover disruption".to_string(),
            ),
            Some(ChangeType::Update) => (
                "R-CHG-UPDATE",
                10,
                "Target configuration or contract update may require consumer adaptation"
                    .to_string(),
            ),
            Some(ChangeType::Scale) => (
                "R-CHG-SCALE",
                5,
                "Target scaling alters runtime capacity or concurrency".to_string(),
            ),
            None => (
                "R-CHG-UNSPECIFIED",
                15,
                "No specific change operation provided; default structural impact weight applied"
                    .to_string(),
            ),
        };
        total += u16::from(chg_pts);
        factors.push(RiskFactor::new(chg_rule, chg_pts, chg_desc));

        // 3. Multi-path exposure (redundancy of exposure paths to this component)
        let matching_paths: Vec<_> = answer
            .paths
            .iter()
            .filter(|p| p.resources.iter().any(|r| r == &ir.resource))
            .collect();
        if matching_paths.len() >= 2 {
            let pts = 10u8;
            total += u16::from(pts);
            factors.push(RiskFactor::new(
                "R-PATH-MULTI",
                pts,
                format!(
                    "Component is exposed via {} distinct dependency paths",
                    matching_paths.len()
                ),
            ));
        }

        // 4. Unconfirmed relationship state along paths reaching this component
        let has_unknown_state = answer.explanation_facts.iter().any(|fact| {
            fact.path.resources.iter().any(|r| r == &ir.resource)
                && fact
                    .relationships
                    .iter()
                    .any(|rel| rel.state == RelationshipState::Unknown)
        });
        if has_unknown_state {
            let pts = 10u8;
            total += u16::from(pts);
            factors.push(RiskFactor::new(
                "R-STATE-UNKNOWN",
                pts,
                "Connecting path includes relationship(s) with unconfirmed (Unknown) evidence state"
                    .to_string(),
            ));
        }

        // 5. Analysis completeness uncertainty penalty
        match answer.completeness.status {
            CompletenessStatus::Degraded => {
                let pts = 10u8;
                total += u16::from(pts);
                factors.push(RiskFactor::new(
                    "R-COMP-DEGRADED",
                    pts,
                    "Analysis completeness is DEGRADED; unobserved dependencies may increase exposure"
                        .to_string(),
                ));
            }
            CompletenessStatus::Partial => {
                let pts = 5u8;
                total += u16::from(pts);
                factors.push(RiskFactor::new(
                    "R-COMP-PARTIAL",
                    pts,
                    "Analysis completeness is PARTIAL; some references remain unresolved"
                        .to_string(),
                ));
            }
            CompletenessStatus::Complete => {}
        }

        // 6. Explicit neutral fallback notice for missing Hard/Soft/Unknown edge classification
        factors.push(RiskFactor::new(
            "R-DEP-UNAVAILABLE",
            0,
            "Dependency criticality classification (Hard/Soft/Unknown) is unavailable; neutral structural scoring applied",
        ));

        let score = total.min(100) as u8;
        let level = RiskLevel::from_score(score);
        let impact_type = ir
            .impact_type
            .clone()
            .unwrap_or_else(|| if ir.depth == 1 { "DIRECT" } else { "INDIRECT" }.to_string());

        ComponentRisk {
            resource: ir.resource.clone(),
            depth: ir.depth,
            impact_type,
            score,
            level,
            factors,
        }
    }

    /// Aggregate overall blast-radius risk.
    ///
    /// Uses maximum component risk as the anchor (rather than averaging, which would
    /// dilute a single critical impact inside a large set of low-risk nodes), then
    /// applies bounded additive modifiers for blast-radius scale, direct fan-in/out
    /// breadth, and deep transitive propagation.
    fn evaluate_overall(
        answer: &ImpactAnswer,
        components: &[ComponentRisk],
    ) -> (u8, Vec<RiskFactor>) {
        let mut factors: Vec<RiskFactor> = Vec::new();

        if components.is_empty() {
            let (rule, pts, desc) = match answer.completeness.status {
                CompletenessStatus::Degraded => (
                    "R-OVR-ZERO-DEGRADED",
                    25u8,
                    "Zero impacted resources identified, but completeness is DEGRADED (unobserved target or missing scope)",
                ),
                CompletenessStatus::Partial => (
                    "R-OVR-ZERO-PARTIAL",
                    10u8,
                    "Zero impacted resources identified under PARTIAL analysis completeness",
                ),
                CompletenessStatus::Complete => (
                    "R-OVR-ZERO",
                    0u8,
                    "No impacted resources identified in complete topology",
                ),
            };
            factors.push(RiskFactor::new(rule, pts, desc));
            return (pts, factors);
        }

        // Anchor at highest individual component score
        let max_comp_score = components.iter().map(|c| c.score).max().unwrap_or(0);
        let mut total = u16::from(max_comp_score);
        factors.push(RiskFactor::new(
            "R-OVR-MAX",
            max_comp_score,
            format!("Anchored at highest individual component risk score ({max_comp_score})"),
        ));

        // Blast-radius scale modifier
        let count = answer.summary.impacted_count.max(components.len());
        if count >= 10 {
            total += 15;
            factors.push(RiskFactor::new(
                "R-OVR-SCALE-LARGE",
                15,
                format!("Large blast radius ({count} impacted components >= 10)"),
            ));
        } else if count >= 5 {
            total += 10;
            factors.push(RiskFactor::new(
                "R-OVR-SCALE-MED",
                10,
                format!("Moderate blast radius ({count} impacted components in 5..=9)"),
            ));
        } else if count >= 2 {
            total += 5;
            factors.push(RiskFactor::new(
                "R-OVR-SCALE-SMALL",
                5,
                format!("Multiple impacted components ({count} in 2..=4)"),
            ));
        }

        // Direct exposure breadth modifier
        if answer.summary.direct_count >= 3 {
            total += 10;
            factors.push(RiskFactor::new(
                "R-OVR-DIRECT-BREADTH",
                10,
                format!(
                    "High direct exposure breadth ({} directly impacted components >= 3)",
                    answer.summary.direct_count
                ),
            ));
        }

        // Deep transitive propagation modifier
        if answer.summary.max_depth >= 3 {
            total += 5;
            factors.push(RiskFactor::new(
                "R-OVR-DEEP-PROP",
                5,
                format!(
                    "Deep transitive propagation (max depth {} >= 3)",
                    answer.summary.max_depth
                ),
            ));
        }

        (total.min(100) as u8, factors)
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::answer::{
        AnswerRelationship, ExplanationFact, ImpactPath, ImpactSummary,
    };
    use crate::diagnostic::{AnalysisCompleteness, Diagnostic};
    use crate::impact::ChangeAssessment;
    use crate::relationship::{Relationship, RelationshipKind};
    use crate::resource::{Provider, ResourceKind};

    fn res(name: &str) -> ResourceIdentity {
        ResourceIdentity::new(
            Provider::new("internal"),
            ResourceKind::new("service"),
            name,
        )
    }

    fn make_answer(
        target: ResourceIdentity,
        impacted: Vec<ImpactedResource>,
        change_type: Option<ChangeType>,
        completeness: AnalysisCompleteness,
    ) -> ImpactAnswer {
        let direct_count = impacted.iter().filter(|i| i.depth == 1).count();
        let indirect_count = impacted.iter().filter(|i| i.depth > 1).count();
        let max_depth = impacted.iter().map(|i| i.depth).max().unwrap_or(0);
        let summary = ImpactSummary::new(impacted.len(), direct_count, indirect_count, max_depth);

        let change_assessment = change_type.map(|ct| ChangeAssessment {
            change_type: ct,
            impact_nature: "POTENTIAL_IMPACT".to_string(),
            assumptions: Vec::new(),
            limitations: Vec::new(),
        });

        ImpactAnswer::new(
            target,
            summary,
            impacted,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            change_assessment,
            completeness,
            Vec::<Diagnostic>::new(),
        )
    }

    #[test]
    fn test_1_zero_impacted_complete() {
        let answer = make_answer(
            res("target-svc"),
            Vec::new(),
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );

        let risk = RiskEngine::evaluate(&answer);
        assert_eq!(risk.score, 0);
        assert_eq!(risk.level, RiskLevel::Low);
        assert!(risk.components.is_empty());
        assert!(risk
            .summary_factors
            .iter()
            .any(|f| f.rule_id == "R-OVR-ZERO"));
    }

    #[test]
    fn test_2_one_direct_impact_delete_vs_scale() {
        let impacted = vec![ImpactedResource::with_details(
            res("api-gateway"),
            1,
            "DIRECT",
            "Direct caller",
        )];

        let delete_answer = make_answer(
            res("auth-svc"),
            impacted.clone(),
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );
        let delete_risk = RiskEngine::evaluate(&delete_answer);
        assert_eq!(delete_risk.components.len(), 1);
        assert_eq!(delete_risk.components[0].score, 65); // 40 direct + 25 delete
        assert_eq!(delete_risk.components[0].level, RiskLevel::High);
        assert_eq!(delete_risk.score, 65);
        assert_eq!(delete_risk.level, RiskLevel::High);

        let scale_answer = make_answer(
            res("auth-svc"),
            impacted,
            Some(ChangeType::Scale),
            AnalysisCompleteness::complete(),
        );
        let scale_risk = RiskEngine::evaluate(&scale_answer);
        assert_eq!(scale_risk.components[0].score, 45); // 40 direct + 5 scale
        assert_eq!(scale_risk.components[0].level, RiskLevel::Medium);
        assert_eq!(scale_risk.score, 45);
        assert_eq!(scale_risk.level, RiskLevel::Medium);
    }

    #[test]
    fn test_3_multiple_direct_impacts_reaches_critical() {
        let impacted = vec![
            ImpactedResource::with_details(res("svc-a"), 1, "DIRECT", "Direct"),
            ImpactedResource::with_details(res("svc-b"), 1, "DIRECT", "Direct"),
            ImpactedResource::with_details(res("svc-c"), 1, "DIRECT", "Direct"),
        ];
        let answer = make_answer(
            res("db-primary"),
            impacted,
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );

        let risk = RiskEngine::evaluate(&answer);
        // Max component = 65; scale(2..=4) = +5; direct_count>=3 = +10 -> 80 (CRITICAL)
        assert_eq!(risk.score, 80);
        assert_eq!(risk.level, RiskLevel::Critical);
        assert!(risk
            .summary_factors
            .iter()
            .any(|f| f.rule_id == "R-OVR-DIRECT-BREADTH"));
    }

    #[test]
    fn test_4_large_blast_radius() {
        let impacted: Vec<ImpactedResource> = (0..12)
            .map(|i| {
                ImpactedResource::with_details(
                    res(&format!("svc-{i:02}")),
                    if i < 2 { 1 } else { 2 },
                    if i < 2 { "DIRECT" } else { "INDIRECT" },
                    "Affected",
                )
            })
            .collect();

        let answer = make_answer(
            res("core-bus"),
            impacted,
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );

        let risk = RiskEngine::evaluate(&answer);
        // Max component = 65; scale >= 10 = +15 -> 80 (CRITICAL)
        assert_eq!(risk.score, 80);
        assert_eq!(risk.level, RiskLevel::Critical);
        assert!(risk
            .summary_factors
            .iter()
            .any(|f| f.rule_id == "R-OVR-SCALE-LARGE"));
    }

    #[test]
    fn test_5_deep_transitive_impacts() {
        let impacted = vec![
            ImpactedResource::with_details(res("hop-1"), 1, "DIRECT", "d1"),
            ImpactedResource::with_details(res("hop-2"), 2, "INDIRECT", "d2"),
            ImpactedResource::with_details(res("hop-3"), 3, "INDIRECT", "d3"),
            ImpactedResource::with_details(res("hop-4"), 4, "INDIRECT", "d4"),
        ];

        let answer = make_answer(
            res("root-db"),
            impacted,
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );

        let risk = RiskEngine::evaluate(&answer);
        // Components sorted by score desc: hop-1 (65), hop-2 (50), hop-3 (40), hop-4 (35)
        assert_eq!(risk.components[0].resource, res("hop-1"));
        assert_eq!(risk.components[0].score, 65);
        assert_eq!(risk.components[1].score, 50);
        assert_eq!(risk.components[2].score, 40);
        assert_eq!(risk.components[3].score, 35);
        // Overall: 65 + 5 (count=4) + 5 (max_depth=4>=3) = 75 (CRITICAL)
        assert_eq!(risk.score, 75);
        assert_eq!(risk.level, RiskLevel::Critical);
        assert!(risk
            .summary_factors
            .iter()
            .any(|f| f.rule_id == "R-OVR-DEEP-PROP"));
    }

    #[test]
    fn test_6_mixed_direct_and_indirect_does_not_average_away_critical_node() {
        // 1 direct high-risk node + 5 deep low-risk nodes under Update (simulated mixed)
        let mut impacted = vec![ImpactedResource::with_details(
            res("critical-gateway"),
            1,
            "DIRECT",
            "Direct",
        )];
        for i in 0..5 {
            impacted.push(ImpactedResource::with_details(
                res(&format!("leaf-{i}")),
                4,
                "INDIRECT",
                "Deep",
            ));
        }
        let answer = make_answer(
            res("shared-config"),
            impacted,
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );

        let risk = RiskEngine::evaluate(&answer);
        // Max component = 50 (40 direct + 10 update); leaf = 20 (10 deep + 10 update)
        // Overall anchored at 50 + 10 (scale=6) + 5 (depth=4) = 65 (HIGH), not diluted to LOW/MEDIUM
        assert_eq!(risk.components[0].score, 50);
        assert_eq!(risk.components[0].level, RiskLevel::High);
        assert_eq!(risk.score, 65);
        assert_eq!(risk.level, RiskLevel::High);
    }

    #[test]
    fn test_7_missing_incomplete_analysis_information() {
        let zero_degraded = make_answer(
            res("missing-svc"),
            Vec::new(),
            Some(ChangeType::Delete),
            AnalysisCompleteness::degraded(vec!["Target unobserved".into()]),
        );
        let zero_risk = RiskEngine::evaluate(&zero_degraded);
        assert_eq!(zero_risk.score, 25);
        assert_eq!(zero_risk.level, RiskLevel::Medium);
        assert!(zero_risk
            .summary_factors
            .iter()
            .any(|f| f.rule_id == "R-OVR-ZERO-DEGRADED"));

        // Component with partial completeness + unknown relationship state
        let target = res("svc-target");
        let caller = res("svc-caller");
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let path = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel.clone()]);
        let ans_rel = AnswerRelationship::new(rel, RelationshipState::Unknown, Vec::new());
        let fact = ExplanationFact::new(path.clone(), vec![ans_rel.clone()], Vec::new());

        let mut partial_answer = make_answer(
            target,
            vec![ImpactedResource::with_details(caller, 1, "DIRECT", "Caller")],
            Some(ChangeType::Update),
            AnalysisCompleteness::partial(vec!["Unresolved reference".into()]),
        );
        partial_answer.paths = vec![path];
        partial_answer.relationships = vec![ans_rel];
        partial_answer.explanation_facts = vec![fact];

        let partial_risk = RiskEngine::evaluate(&partial_answer);
        // 40 (direct) + 10 (update) + 10 (unknown state) + 5 (partial completeness) = 65 (HIGH)
        assert_eq!(partial_risk.components[0].score, 65);
        assert!(partial_risk.components[0]
            .factors
            .iter()
            .any(|f| f.rule_id == "R-STATE-UNKNOWN"));
        assert!(partial_risk.components[0]
            .factors
            .iter()
            .any(|f| f.rule_id == "R-COMP-PARTIAL"));
        assert!(partial_risk.components[0]
            .factors
            .iter()
            .any(|f| f.rule_id == "R-DEP-UNAVAILABLE"));
    }

    #[test]
    fn test_8_different_change_types() {
        let impacted = vec![ImpactedResource::with_details(
            res("consumer"),
            1,
            "DIRECT",
            "Direct",
        )];

        let score_for = |ct: Option<ChangeType>| {
            let ans = make_answer(
                res("provider"),
                impacted.clone(),
                ct,
                AnalysisCompleteness::complete(),
            );
            RiskEngine::evaluate(&ans).components[0].score
        };

        assert_eq!(score_for(Some(ChangeType::Delete)), 65);
        assert_eq!(score_for(Some(ChangeType::Replace)), 55);
        assert_eq!(score_for(Some(ChangeType::Update)), 50);
        assert_eq!(score_for(Some(ChangeType::Scale)), 45);
        assert_eq!(score_for(None), 55);
    }

    #[test]
    fn test_9_boundary_scores_for_risk_thresholds() {
        assert_eq!(RiskLevel::from_score(0), RiskLevel::Low);
        assert_eq!(RiskLevel::from_score(24), RiskLevel::Low);
        assert_eq!(RiskLevel::from_score(25), RiskLevel::Medium);
        assert_eq!(RiskLevel::from_score(49), RiskLevel::Medium);
        assert_eq!(RiskLevel::from_score(50), RiskLevel::High);
        assert_eq!(RiskLevel::from_score(74), RiskLevel::High);
        assert_eq!(RiskLevel::from_score(75), RiskLevel::Critical);
        assert_eq!(RiskLevel::from_score(100), RiskLevel::Critical);
    }

    #[test]
    fn test_10_determinism_identical_inputs_identical_outputs() {
        let impacted = vec![
            ImpactedResource::with_details(res("svc-z"), 2, "INDIRECT", "d2"),
            ImpactedResource::with_details(res("svc-a"), 1, "DIRECT", "d1"),
            ImpactedResource::with_details(res("svc-m"), 2, "INDIRECT", "d2"),
        ];
        let answer = make_answer(
            res("target"),
            impacted,
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );

        let run1 = RiskEngine::evaluate(&answer);
        let run2 = RiskEngine::evaluate(&answer);
        assert_eq!(run1, run2);

        // Verify deterministic canonical tie-breaking at same score/depth
        assert_eq!(run1.components[0].resource, res("svc-a"));
        assert_eq!(run1.components[1].resource, res("svc-m"));
        assert_eq!(run1.components[2].resource, res("svc-z"));
    }

    #[test]
    fn test_score_clamping_at_100() {
        let target = res("db");
        let caller = res("api");
        let rel1 = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let rel2 = Relationship::new(caller.clone(), target.clone(), RelationshipKind::READS_FROM);
        let path1 = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel1.clone()]);
        let path2 = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel2.clone()]);
        let ans_rel1 = AnswerRelationship::new(rel1, RelationshipState::Unknown, Vec::new());

        let mut answer = make_answer(
            target,
            vec![
                ImpactedResource::with_details(caller.clone(), 1, "DIRECT", "d1"),
                ImpactedResource::with_details(res("c2"), 1, "DIRECT", "d1"),
                ImpactedResource::with_details(res("c3"), 1, "DIRECT", "d1"),
            ],
            Some(ChangeType::Delete),
            AnalysisCompleteness::degraded(vec!["Degraded".into()]),
        );
        answer.paths = vec![path1.clone(), path2];
        answer.explanation_facts = vec![ExplanationFact::new(path1, vec![ans_rel1], Vec::new())];

        let risk = RiskEngine::evaluate(&answer);
        // Component api: 40 + 25 + 10 (multi-path) + 10 (unknown) + 10 (degraded) = 95
        // Overall: 95 + 5 (count=3) + 10 (direct>=3) = 110 -> clamped to 100
        assert_eq!(risk.components[0].score, 95);
        assert_eq!(risk.score, 100);
        assert_eq!(risk.level, RiskLevel::Critical);
    }
}

//! WhatBreaks Structured Output Assembly Engine
//!
//! Composes the authoritative [`ImpactAnswer`] and derived deterministic intelligence
//! modules ([`RiskEngine`], [`ConfidenceEngine`], [`ExplainEngine`], and [`RecommendationEngine`])
//! into a single, cohesive, structured [`AnalysisOutput`].
//!
//! # Architecture
//!
//! This module serves strictly as an assembly and orchestration layer. It does not
//! implement graph traversal, impact propagation, or domain intelligence rules.
//!
//! The deterministic execution sequence:
//! 1. Accepts an authoritative [`ImpactAnswer`].
//! 2. Evaluates risk via [`RiskEngine::evaluate`].
//! 3. Evaluates evidential confidence via [`ConfidenceEngine::evaluate`].
//! 4. Generates structured explanations via [`ExplainEngine::explain`].
//! 5. Generates actionable recommendations via [`RecommendationEngine::generate`].
//! 6. Runs lightweight assembly consistency checks (surfaces warnings if any inconsistencies are found).
//! 7. Assembles the consolidated [`AnalysisOutput`] with stable, deterministic metadata.
//!
//! # Determinism
//!
//! The assembly is 100% deterministic:
//! - No timestamps or wall-clock times are generated during assembly.
//! - Static crate metadata (`CARGO_PKG_VERSION`) is used for versioning.
//! - Warnings and collection outputs maintain deterministic sorting.
//! - Identical inputs always yield identical outputs.
//!
//! # Limitations
//!
//! - [`ImpactAnswer`] in the current core engine does not implement `serde::Serialize` or
//!   `serde::Deserialize`. As a result, [`AnalysisOutput`] derives [`Debug`], [`Clone`],
//!   [`PartialEq`], and [`Eq`]. Downstream presentation layers or gRPC mappings can access
//!   the structured subfields or individually serializable components ([`AnalysisMetadata`],
//!   [`OutputStatus`], [`OutputSummary`], [`AssemblyWarning`], [`BlastRadiusRisk`],
//!   [`AnalysisConfidence`], [`ImpactExplanation`], [`RecommendationSet`]).

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::answer::ImpactAnswer;
use crate::confidence::{AnalysisConfidence, ConfidenceEngine, ConfidenceLevel};
use crate::diagnostic::CompletenessStatus;
use crate::explain::{ExplainEngine, ImpactExplanation};
use crate::recommendations::{RecommendationEngine, RecommendationSet};
use crate::resource::ResourceIdentity;
use crate::risk::{BlastRadiusRisk, RiskEngine, RiskLevel};

// ---------------------------------------------------------------------------
// OutputStatus
// ---------------------------------------------------------------------------

/// High-level analysis execution status grounded in the underlying completeness status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OutputStatus {
    /// Topology and observations were complete; no degraded or unobserved boundaries.
    Complete,
    /// Partial graph or telemetry coverage; unmodeled dependencies may exist.
    Partial,
    /// Unobserved target, missing scope, or significant telemetry gaps.
    Degraded,
}

impl OutputStatus {
    /// Convert an internal [`CompletenessStatus`] into an [`OutputStatus`].
    pub fn from_completeness(status: CompletenessStatus) -> Self {
        match status {
            CompletenessStatus::Complete => Self::Complete,
            CompletenessStatus::Partial => Self::Partial,
            CompletenessStatus::Degraded => Self::Degraded,
        }
    }

    /// String representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "COMPLETE",
            Self::Partial => "PARTIAL",
            Self::Degraded => "DEGRADED",
        }
    }
}

impl fmt::Display for OutputStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

// ---------------------------------------------------------------------------
// AnalysisMetadata
// ---------------------------------------------------------------------------

/// Stable, static metadata associated with an assembled analysis output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisMetadata {
    /// Name of the core analysis engine.
    pub engine_name: String,
    /// Version of the core analysis engine crate.
    pub engine_version: String,
    /// Specification / schema version of the output structure.
    pub schema_version: String,
}

impl Default for AnalysisMetadata {
    fn default() -> Self {
        Self {
            engine_name: "WhatBreaks Core Engine".to_string(),
            engine_version: env!("CARGO_PKG_VERSION").to_string(),
            schema_version: "1.0.0".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// OutputSummary
// ---------------------------------------------------------------------------

/// Top-level executive summary of the assembled analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputSummary {
    /// Primary target resource evaluated.
    pub target: ResourceIdentity,
    /// Analysis coverage and completeness status.
    pub status: OutputStatus,
    /// Total count of impacted dependent resources.
    pub impacted_count: usize,
    /// Count of directly impacted dependents (hop depth 1).
    pub direct_count: usize,
    /// Count of indirectly impacted dependents (hop depth > 1).
    pub indirect_count: usize,
    /// Maximum graph propagation hop depth.
    pub max_depth: usize,
    /// Overall blast-radius risk tier.
    pub risk_level: RiskLevel,
    /// Overall blast-radius risk score (0–100).
    pub risk_score: u8,
    /// Overall evidential confidence tier.
    pub confidence_level: ConfidenceLevel,
    /// Overall evidential confidence score (0–100).
    pub confidence_score: u8,
    /// Total number of generated engineering recommendations.
    pub recommendation_count: usize,
    /// Number of assembly-level consistency warnings identified.
    pub warning_count: usize,
}

// ---------------------------------------------------------------------------
// AssemblyWarning
// ---------------------------------------------------------------------------

/// Lightweight structured warning recording an inconsistency between engine artifacts.
///
/// Note: Warnings do not alter or rewrite underlying engine findings; they surface
/// anomalies for inspection.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AssemblyWarning {
    /// Stable warning identifier code.
    pub code: String,
    /// Descriptive explanation of the detected anomaly.
    pub message: String,
}

impl AssemblyWarning {
    /// Create a new [`AssemblyWarning`].
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// AnalysisOutput
// ---------------------------------------------------------------------------

/// Consolidated, top-level analysis result integrating impact, risk, confidence,
/// explanations, and recommendations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisOutput {
    /// Engine metadata and schema version.
    pub metadata: AnalysisMetadata,
    /// Overall analysis completeness status.
    pub status: OutputStatus,
    /// High-level executive summary metrics.
    pub summary: OutputSummary,
    /// Authoritative source impact analysis.
    pub answer: ImpactAnswer,
    /// Blast-radius and per-component risk classification.
    pub risk: BlastRadiusRisk,
    /// Evidential confidence assessment and factor breakdown.
    pub confidence: AnalysisConfidence,
    /// Traceable, structured explanations and propagation chains.
    pub explanation: ImpactExplanation,
    /// Prioritized, actionable engineering recommendations.
    pub recommendations: RecommendationSet,
    /// Structural consistency warnings generated during assembly.
    pub warnings: Vec<AssemblyWarning>,
}

impl AnalysisOutput {
    /// Returns true if no consistency warnings were encountered during assembly.
    pub fn is_clean(&self) -> bool {
        self.warnings.is_empty()
    }
}

// ---------------------------------------------------------------------------
// OutputAssembler
// ---------------------------------------------------------------------------

/// Stateless orchestrator that executes the analysis modules in sequence and
/// composes the final [`AnalysisOutput`].
#[derive(Debug, Clone, Copy, Default)]
pub struct OutputAssembler;

impl OutputAssembler {
    /// Assemble a complete [`AnalysisOutput`] from an authoritative [`ImpactAnswer`].
    pub fn assemble(answer: &ImpactAnswer) -> AnalysisOutput {
        // Step 1: Evaluate structural and operational risk
        let risk = RiskEngine::evaluate(answer);

        // Step 2: Evaluate evidential confidence and support
        let confidence = ConfidenceEngine::evaluate(answer);

        // Step 3: Generate structured explanations and propagation facts
        let explanation = ExplainEngine::explain(answer);

        // Step 4: Generate grounded engineering recommendations
        let recommendations =
            RecommendationEngine::generate(answer, &risk, &confidence, &explanation);

        // Step 5: Perform lightweight assembly consistency checks
        let warnings =
            Self::check_consistency(answer, &risk, &confidence, &explanation, &recommendations);

        // Step 6: Derive top-level status and summary
        let status = OutputStatus::from_completeness(answer.completeness.status);

        let summary = OutputSummary {
            target: answer.target.clone(),
            status,
            impacted_count: answer.impacted_resources.len(),
            direct_count: answer.summary.direct_count,
            indirect_count: answer.summary.indirect_count,
            max_depth: answer.summary.max_depth,
            risk_level: risk.level,
            risk_score: risk.score,
            confidence_level: confidence.level,
            confidence_score: confidence.score,
            recommendation_count: recommendations.recommendations.len(),
            warning_count: warnings.len(),
        };

        AnalysisOutput {
            metadata: AnalysisMetadata::default(),
            status,
            summary,
            answer: answer.clone(),
            risk,
            confidence,
            explanation,
            recommendations,
            warnings,
        }
    }

    /// Perform lightweight assembly consistency checks across all generated artifacts.
    ///
    /// Checks:
    /// - Target identity remains uniform across risk, confidence, explain, and recommendation sets.
    /// - Component identities in derived outputs correspond to the source impact answer scope.
    /// - Answer summary metrics accurately reflect the impacted resources collection.
    pub fn check_consistency(
        answer: &ImpactAnswer,
        risk: &BlastRadiusRisk,
        confidence: &AnalysisConfidence,
        explanation: &ImpactExplanation,
        recommendations: &RecommendationSet,
    ) -> Vec<AssemblyWarning> {
        let mut warnings = Vec::new();

        // 1. Target identity checks across all modules
        if risk.target != answer.target {
            warnings.push(AssemblyWarning::new(
                "WARN-TARGET-MISMATCH-RISK",
                format!(
                    "Risk target '{}' does not match answer target '{}'",
                    risk.target.provider_id, answer.target.provider_id
                ),
            ));
        }
        if confidence.target != answer.target {
            warnings.push(AssemblyWarning::new(
                "WARN-TARGET-MISMATCH-CONFIDENCE",
                format!(
                    "Confidence target '{}' does not match answer target '{}'",
                    confidence.target.provider_id, answer.target.provider_id
                ),
            ));
        }
        if explanation.target != answer.target {
            warnings.push(AssemblyWarning::new(
                "WARN-TARGET-MISMATCH-EXPLAIN",
                format!(
                    "Explanation target '{}' does not match answer target '{}'",
                    explanation.target.provider_id, answer.target.provider_id
                ),
            ));
        }
        if recommendations.target != answer.target {
            warnings.push(AssemblyWarning::new(
                "WARN-TARGET-MISMATCH-RECS",
                format!(
                    "Recommendations target '{}' does not match answer target '{}'",
                    recommendations.target.provider_id, answer.target.provider_id
                ),
            ));
        }

        // 2. Component containment: verify derived component identities correspond to answer scope
        let impacted_set: HashSet<&ResourceIdentity> = answer
            .impacted_resources
            .iter()
            .map(|ir| &ir.resource)
            .collect();

        for comp in &risk.components {
            if !impacted_set.contains(&comp.resource) {
                warnings.push(AssemblyWarning::new(
                    "WARN-UNTRACKED-RISK-COMPONENT",
                    format!(
                        "Risk component '{}' is not present in answer impacted resources",
                        comp.resource.provider_id
                    ),
                ));
            }
        }

        for comp in &explanation.components {
            if !impacted_set.contains(&comp.resource) {
                warnings.push(AssemblyWarning::new(
                    "WARN-UNTRACKED-EXPLAIN-COMPONENT",
                    format!(
                        "Explanation component '{}' is not present in answer impacted resources",
                        comp.resource.provider_id
                    ),
                ));
            }
        }

        // Build valid scope set for recommendations: target, impacted resources, relationships, paths
        let mut valid_components: HashSet<&ResourceIdentity> = impacted_set.clone();
        valid_components.insert(&answer.target);
        for ar in &answer.relationships {
            valid_components.insert(&ar.relationship.source);
            valid_components.insert(&ar.relationship.target);
        }
        for p in &answer.paths {
            for r in &p.resources {
                valid_components.insert(r);
            }
        }

        for rec in &recommendations.recommendations {
            for comp in &rec.affected_components {
                if !valid_components.contains(comp) {
                    warnings.push(AssemblyWarning::new(
                        "WARN-UNTRACKED-REC-COMPONENT",
                        format!(
                            "Recommendation '{}' references component '{}' not found in answer scope",
                            rec.rule_id, comp.provider_id
                        ),
                    ));
                }
            }
        }

        // 3. Summary count consistency
        if answer.summary.impacted_count != answer.impacted_resources.len() {
            warnings.push(AssemblyWarning::new(
                "WARN-SUMMARY-COUNT-MISMATCH",
                format!(
                    "Answer summary impacted_count ({}) does not match impacted_resources count ({})",
                    answer.summary.impacted_count,
                    answer.impacted_resources.len()
                ),
            ));
        }
        if answer.summary.direct_count + answer.summary.indirect_count
            != answer.impacted_resources.len()
        {
            warnings.push(AssemblyWarning::new(
                "WARN-SUMMARY-DEPTH-COUNT-MISMATCH",
                format!(
                    "Sum of direct ({}) and indirect ({}) does not match impacted_resources count ({})",
                    answer.summary.direct_count,
                    answer.summary.indirect_count,
                    answer.impacted_resources.len()
                ),
            ));
        }

        // Sort and deduplicate warnings deterministically
        warnings.sort();
        warnings.dedup();
        warnings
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
    use crate::diagnostic::{
        diagnostic_code, AnalysisCompleteness, Diagnostic, DiagnosticRelevance, DiagnosticSeverity,
    };
    use crate::evidence::{CollectorId, EvidenceId, EvidenceSource, ObservationType};
    use crate::history::RelationshipState;
    use crate::impact::{ChangeAssessment, ChangeType, ImpactedResource};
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
            EvidenceSource::new(Provider::new("internal"), CollectorId::new("test-agent")),
            Utc::now(),
            ObservationType::new("RUNTIME_CONNECTION"),
        )
    }

    fn make_rel(
        src: &str,
        tgt: &str,
        _kind: &str,
        state: RelationshipState,
        ev_ids: Vec<EvidenceId>,
    ) -> AnswerRelationship {
        AnswerRelationship::new(
            Relationship::new(res(src), res(tgt), RelationshipKind::CALLS),
            state,
            ev_ids,
        )
    }

    fn make_diag(
        code: &str,
        severity: DiagnosticSeverity,
        relevance: DiagnosticRelevance,
        impact: CompletenessStatus,
        target_res: ResourceIdentity,
    ) -> Diagnostic {
        Diagnostic {
            code: code.to_string(),
            severity,
            message: format!("Diagnostic {code}"),
            target: Some(target_res),
            referenced_resource: None,
            unresolved_endpoint: None,
            scope: None,
            supporting_evidence_ids: Vec::new(),
            relevance,
            completeness_impact: impact,
            first_observed_at: None,
            last_observed_at: None,
        }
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

    // 1. Complete zero-impact analysis
    #[test]
    fn test_zero_impact_complete() {
        let target = res("auth-svc");
        let answer = base_answer(
            target.clone(),
            Vec::new(),
            Some(ChangeType::Scale),
            AnalysisCompleteness::complete(),
        );

        let output = OutputAssembler::assemble(&answer);

        assert_eq!(output.status, OutputStatus::Complete);
        assert_eq!(output.summary.impacted_count, 0);
        assert_eq!(output.summary.risk_level, RiskLevel::Low);
        assert_eq!(output.summary.risk_score, 0);
        assert_eq!(output.summary.confidence_level, ConfidenceLevel::High);
        assert!(output.is_clean());
        assert!(!output.recommendations.recommendations.is_empty());
        assert_eq!(output.explanation.components.len(), 0);
    }

    // 2. Direct impact analysis
    #[test]
    fn test_direct_impact_assembly() {
        let target = res("user-db");
        let ev1 = make_evidence(EvidenceId::new());
        let rel1 = make_rel(
            "user-svc",
            "user-db",
            "CONNECTS_TO",
            RelationshipState::Supported,
            vec![ev1.id],
        );
        let path1 = ImpactPath::new(
            vec![res("user-db"), res("user-svc")],
            vec![rel1.relationship.clone()],
        );

        let impacted = vec![ImpactedResource::new(res("user-svc"), 1)];
        let mut answer = base_answer(
            target.clone(),
            impacted,
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );
        answer.evidence.push(ev1);
        answer.relationships.push(rel1.clone());
        answer.paths.push(path1.clone());
        answer.explanation_facts.push(ExplanationFact::new(
            path1,
            vec![rel1.clone()],
            rel1.evidence_ids.clone(),
        ));

        let output = OutputAssembler::assemble(&answer);

        assert_eq!(output.status, OutputStatus::Complete);
        assert_eq!(output.summary.impacted_count, 1);
        assert_eq!(output.summary.direct_count, 1);
        assert_eq!(output.summary.indirect_count, 0);
        assert_eq!(output.summary.max_depth, 1);
        assert!(output.is_clean());
        assert_eq!(output.explanation.components.len(), 1);
        assert_eq!(output.explanation.components[0].depth, 1);
    }

    // 3. Indirect/transitive impact analysis
    #[test]
    fn test_indirect_transitive_impact_assembly() {
        let target = res("core-db");
        let ev1 = make_evidence(EvidenceId::new());
        let ev2 = make_evidence(EvidenceId::new());

        let rel1 = make_rel(
            "order-svc",
            "core-db",
            "CALLS",
            RelationshipState::Supported,
            vec![ev1.id],
        );
        let rel2 = make_rel(
            "gateway",
            "order-svc",
            "CALLS",
            RelationshipState::Supported,
            vec![ev2.id],
        );

        let path1 = ImpactPath::new(
            vec![res("core-db"), res("order-svc")],
            vec![rel1.relationship.clone()],
        );
        let path2 = ImpactPath::new(
            vec![res("core-db"), res("order-svc"), res("gateway")],
            vec![rel1.relationship.clone(), rel2.relationship.clone()],
        );

        let impacted = vec![
            ImpactedResource::new(res("order-svc"), 1),
            ImpactedResource::new(res("gateway"), 2),
        ];

        let mut answer = base_answer(
            target.clone(),
            impacted,
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );
        answer.evidence.extend(vec![ev1, ev2]);
        answer
            .relationships
            .extend(vec![rel1.clone(), rel2.clone()]);
        answer.paths.extend(vec![path1.clone(), path2.clone()]);
        answer.explanation_facts.push(ExplanationFact::new(
            path1,
            vec![rel1.clone()],
            rel1.evidence_ids.clone(),
        ));
        answer.explanation_facts.push(ExplanationFact::new(
            path2,
            vec![rel1, rel2.clone()],
            rel2.evidence_ids.clone(),
        ));

        let output = OutputAssembler::assemble(&answer);

        assert_eq!(output.status, OutputStatus::Complete);
        assert_eq!(output.summary.impacted_count, 2);
        assert_eq!(output.summary.direct_count, 1);
        assert_eq!(output.summary.indirect_count, 1);
        assert_eq!(output.summary.max_depth, 2);
        assert!(output.is_clean());
        assert_eq!(output.explanation.propagations.len(), 2);
    }

    // 4. High-risk analysis assembly
    #[test]
    fn test_high_risk_analysis_assembly() {
        let target = res("auth-core");
        let impacted = vec![
            ImpactedResource::new(res("svc-1"), 1),
            ImpactedResource::new(res("svc-2"), 1),
            ImpactedResource::new(res("svc-3"), 1),
            ImpactedResource::new(res("svc-4"), 2),
            ImpactedResource::new(res("svc-5"), 3),
        ];

        let answer = base_answer(
            target,
            impacted,
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );

        let output = OutputAssembler::assemble(&answer);

        assert!(
            output.summary.risk_level >= RiskLevel::High,
            "Delete operation with 5 impacted resources must yield HIGH or CRITICAL risk"
        );
        assert!(
            output
                .recommendations
                .recommendations
                .iter()
                .any(|r| r.rule_id == "REC-ROLLBACK-HIGH-RISK"),
            "High risk must trigger rollback preparation recommendation"
        );
        assert!(output.is_clean());
    }

    // 5. Low-confidence analysis assembly
    #[test]
    fn test_low_confidence_analysis_assembly() {
        let target = res("unmonitored-svc");
        let impacted = vec![ImpactedResource::new(res("consumer-1"), 1)];

        let diag = make_diag(
            diagnostic_code::UNRESOLVED_REFERENCE,
            DiagnosticSeverity::Error,
            DiagnosticRelevance::BlastRadius,
            CompletenessStatus::Degraded,
            target.clone(),
        );

        let mut answer = base_answer(
            target,
            impacted,
            Some(ChangeType::Scale),
            AnalysisCompleteness::degraded(vec!["Critical collector offline".into()]),
        );
        answer.diagnostics.push(diag);

        let output = OutputAssembler::assemble(&answer);

        assert_eq!(output.status, OutputStatus::Degraded);
        assert_eq!(output.summary.confidence_level, ConfidenceLevel::Low);
        assert!(
            output
                .recommendations
                .recommendations
                .iter()
                .any(|r| r.rule_id == "REC-INVESTIGATE-INCOMPLETE"),
            "Low confidence must trigger investigative recommendation"
        );
        assert!(output.is_clean());
    }

    // 6. Unknown relationships handling
    #[test]
    fn test_unknown_relationships_assembly() {
        let target = res("legacy-db");
        let rel1 = make_rel(
            "unknown-consumer",
            "legacy-db",
            "CONNECTS_TO",
            RelationshipState::Unknown,
            Vec::new(),
        );
        let path1 = ImpactPath::new(
            vec![res("legacy-db"), res("unknown-consumer")],
            vec![rel1.relationship.clone()],
        );

        let impacted = vec![ImpactedResource::new(res("unknown-consumer"), 1)];
        let mut answer = base_answer(
            target,
            impacted,
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );
        answer.relationships.push(rel1.clone());
        answer.paths.push(path1.clone());
        answer
            .explanation_facts
            .push(ExplanationFact::new(path1, vec![rel1], Vec::new()));

        let output = OutputAssembler::assemble(&answer);

        assert!(
            output
                .recommendations
                .recommendations
                .iter()
                .any(|r| r.rule_id == "REC-DEP-REVIEW-UNKNOWN"),
            "Unknown relationship state must trigger dependency review recommendation"
        );
        assert!(
            output
                .explanation
                .uncertainties_and_limitations
                .iter()
                .any(|u| u.rule_id == "EXP-UNKNOWN"),
            "Unknown relationship must be reflected in explanation uncertainties"
        );
        assert!(output.is_clean());
    }

    // 7. Partial completeness assembly
    #[test]
    fn test_partial_completeness_assembly() {
        let target = res("cache-svc");
        let diag = make_diag(
            diagnostic_code::INCOMPLETE_SCOPE,
            DiagnosticSeverity::Warning,
            DiagnosticRelevance::BlastRadius,
            CompletenessStatus::Partial,
            target.clone(),
        );

        let mut answer = base_answer(
            target,
            Vec::new(),
            Some(ChangeType::Scale),
            AnalysisCompleteness::partial(vec!["Traversal hop limit reached".into()]),
        );
        answer.diagnostics.push(diag);

        let output = OutputAssembler::assemble(&answer);

        assert_eq!(output.status, OutputStatus::Partial);
        assert_eq!(output.summary.status, OutputStatus::Partial);
        assert!(output.is_clean());
    }

    // 8. Degraded completeness assembly
    #[test]
    fn test_degraded_completeness_assembly() {
        let target = res("storage-svc");
        let diag = make_diag(
            diagnostic_code::UNOBSERVED_TARGET,
            DiagnosticSeverity::Error,
            DiagnosticRelevance::Target,
            CompletenessStatus::Degraded,
            target.clone(),
        );

        let mut answer = base_answer(
            target,
            Vec::new(),
            Some(ChangeType::Delete),
            AnalysisCompleteness::degraded(vec!["Target not found in observation store".into()]),
        );
        answer.diagnostics.push(diag);

        let output = OutputAssembler::assemble(&answer);

        assert_eq!(output.status, OutputStatus::Degraded);
        assert_eq!(output.summary.status, OutputStatus::Degraded);
        assert!(output.is_clean());
    }

    // 9. Consistent target identity across outputs
    #[test]
    fn test_consistent_target_identity_across_outputs() {
        let target = res("identity-hub");
        let answer = base_answer(
            target.clone(),
            vec![ImpactedResource::new(res("client-app"), 1)],
            Some(ChangeType::Scale),
            AnalysisCompleteness::complete(),
        );

        let output = OutputAssembler::assemble(&answer);

        assert_eq!(output.summary.target, target);
        assert_eq!(output.answer.target, target);
        assert_eq!(output.risk.target, target);
        assert_eq!(output.confidence.target, target);
        assert_eq!(output.explanation.target, target);
        assert_eq!(output.recommendations.target, target);
        assert!(output.is_clean());
    }

    // 10. Derived components remain within source impact results
    #[test]
    fn test_derived_components_within_source_impact_scope() {
        let target = res("api-gateway");
        let comp1 = res("order-svc");
        let comp2 = res("payment-svc");
        let impacted = vec![
            ImpactedResource::new(comp1.clone(), 1),
            ImpactedResource::new(comp2.clone(), 2),
        ];

        let answer = base_answer(
            target,
            impacted,
            Some(ChangeType::Scale),
            AnalysisCompleteness::complete(),
        );

        let output = OutputAssembler::assemble(&answer);

        let source_impacted: HashSet<&ResourceIdentity> = output
            .answer
            .impacted_resources
            .iter()
            .map(|i| &i.resource)
            .collect();

        for risk_comp in &output.risk.components {
            assert!(
                source_impacted.contains(&risk_comp.resource),
                "Risk component {:?} must be in source impacted resources",
                risk_comp.resource
            );
        }

        for exp_comp in &output.explanation.components {
            assert!(
                source_impacted.contains(&exp_comp.resource),
                "Explanation component {:?} must be in source impacted resources",
                exp_comp.resource
            );
        }
    }

    // 11. Deterministic repeated assembly
    #[test]
    fn test_deterministic_repeated_assembly() {
        let target = res("billing-db");
        let ev1 = make_evidence(EvidenceId::new());
        let rel1 = make_rel(
            "billing-svc",
            "billing-db",
            "CONNECTS_TO",
            RelationshipState::Supported,
            vec![ev1.id],
        );
        let path1 = ImpactPath::new(
            vec![res("billing-db"), res("billing-svc")],
            vec![rel1.relationship.clone()],
        );

        let impacted = vec![ImpactedResource::new(res("billing-svc"), 1)];
        let mut answer = base_answer(
            target,
            impacted,
            Some(ChangeType::Replace),
            AnalysisCompleteness::complete(),
        );
        answer.evidence.push(ev1);
        answer.relationships.push(rel1.clone());
        answer.paths.push(path1.clone());
        answer.explanation_facts.push(ExplanationFact::new(
            path1,
            vec![rel1.clone()],
            rel1.evidence_ids.clone(),
        ));

        let output1 = OutputAssembler::assemble(&answer);
        let output2 = OutputAssembler::assemble(&answer);

        assert_eq!(
            output1, output2,
            "Repeated assembly must produce identical outputs"
        );
    }

    // 12. Output preserves traceability to evidence/rule references
    #[test]
    fn test_output_preserves_traceability() {
        let target = res("auth-cache");
        let ev_id = EvidenceId::new();
        let ev = make_evidence(ev_id);
        let rel = make_rel(
            "auth-svc",
            "auth-cache",
            "CALLS",
            RelationshipState::Supported,
            vec![ev_id],
        );
        let path = ImpactPath::new(
            vec![res("auth-cache"), res("auth-svc")],
            vec![rel.relationship.clone()],
        );

        let impacted = vec![ImpactedResource::new(res("auth-svc"), 1)];
        let mut answer = base_answer(
            target,
            impacted,
            Some(ChangeType::Scale),
            AnalysisCompleteness::complete(),
        );
        answer.evidence.push(ev);
        answer.relationships.push(rel.clone());
        answer.paths.push(path.clone());
        answer.explanation_facts.push(ExplanationFact::new(
            path,
            vec![rel.clone()],
            rel.evidence_ids.clone(),
        ));

        let output = OutputAssembler::assemble(&answer);

        // Check evidence traceability in explanation
        let found_ev = output
            .explanation
            .supporting_evidence
            .iter()
            .any(|e| e.id == ev_id && e.resolved);
        assert!(found_ev, "Evidence ID must be traced in explanation");

        // Check rule ID traceability in risk and confidence
        assert!(!output.risk.summary_factors.is_empty());
        assert!(!output.confidence.factors.is_empty());

        // Check rule references in recommendations
        for rec in &output.recommendations.recommendations {
            assert!(
                !rec.references.rule_references.is_empty() || !rec.triggers.is_empty(),
                "Recommendation {} must retain rule/trigger references",
                rec.rule_id
            );
        }
    }

    // 13. Assembly warnings when inconsistencies are detectable
    #[test]
    fn test_assembly_warnings_on_detectable_inconsistencies() {
        let target = res("primary-target");
        let foreign_target = res("foreign-target");
        let impacted = vec![ImpactedResource::new(res("client-1"), 1)];

        let answer = base_answer(
            target.clone(),
            impacted,
            Some(ChangeType::Scale),
            AnalysisCompleteness::complete(),
        );

        let risk = RiskEngine::evaluate(&answer);
        let confidence = ConfidenceEngine::evaluate(&answer);
        let explanation = ExplainEngine::explain(&answer);
        let mut recommendations =
            RecommendationEngine::generate(&answer, &risk, &confidence, &explanation);

        // Intentionally create inconsistencies to verify warning detector
        let mut mismatched_risk = risk.clone();
        mismatched_risk.target = foreign_target.clone();

        // Introduce a recommendation referencing an untracked foreign resource
        let foreign_comp = res("untracked-foreign-ghost");
        recommendations
            .recommendations
            .push(crate::recommendations::EngineeringRecommendation {
                rule_id: "REC-TEST-FOREIGN".to_string(),
                category: crate::recommendations::RecommendationCategory::Investigation,
                priority: crate::recommendations::RecommendationPriority::Low,
                title: "Test foreign ref".to_string(),
                action: "Investigate foreign ghost component".to_string(),
                triggers: Vec::new(),
                affected_components: vec![foreign_comp],
                references: crate::recommendations::RecommendationEvidence {
                    evidence_ids: Vec::new(),
                    rule_references: Vec::new(),
                },
                uncertainty_note: None,
            });

        let warnings = OutputAssembler::check_consistency(
            &answer,
            &mismatched_risk,
            &confidence,
            &explanation,
            &recommendations,
        );

        assert!(
            warnings
                .iter()
                .any(|w| w.code == "WARN-TARGET-MISMATCH-RISK"),
            "Must detect target mismatch warning"
        );
        assert!(
            warnings
                .iter()
                .any(|w| w.code == "WARN-UNTRACKED-REC-COMPONENT"),
            "Must detect untracked recommendation component warning"
        );
    }
}

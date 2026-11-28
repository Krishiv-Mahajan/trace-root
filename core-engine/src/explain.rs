//! WhatBreaks Deterministic Explanation Engine
//!
//! Transforms an authoritative [`ImpactAnswer`] into structured, human-readable,
//! evidence-backed explanations suitable for API serialization and UI rendering.
//!
//! # Design Principles
//!
//! - **No Independent Traversal**: Consumes [`ImpactAnswer`] as the single
//!   source of truth. Never runs graph traversal, BFS, or impact detection.
//! - **Factual & Hedged**: Describes what the engine observed ("potentially
//!   affected", "exposed via") and never asserts guaranteed failure.
//! - **No Fabricated Semantics**: Never invents relationships, evidence, or
//!   unavailable dependency types (`Hard`/`Soft`/`Unknown`).
//! - **Facts vs. Limitations**: Clearly separates observed structural facts
//!   from analysis uncertainties, unresolved evidence, and change limitations.
//! - **Deterministic**: Identical [`ImpactAnswer`] inputs always produce
//!   identical outputs and ordering.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::answer::{
    AnswerEvidence, AnswerRelationship, ExplanationFact, ImpactAnswer, ImpactPath,
};
use crate::diagnostic::CompletenessStatus;
use crate::evidence::EvidenceId;
use crate::history::RelationshipState;
use crate::impact::ImpactedResource;
use crate::relationship::Relationship;
use crate::resource::ResourceIdentity;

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

#[inline]
fn cmp_resource_identity(a: &ResourceIdentity, b: &ResourceIdentity) -> std::cmp::Ordering {
    resource_key(a).cmp(&resource_key(b))
}

#[inline]
fn cmp_relationship_expl(
    a: &RelationshipExplanation,
    b: &RelationshipExplanation,
) -> std::cmp::Ordering {
    resource_key(&a.source)
        .cmp(&resource_key(&b.source))
        .then_with(|| resource_key(&a.target).cmp(&resource_key(&b.target)))
        .then_with(|| a.kind.cmp(&b.kind))
}

#[inline]
fn cmp_chain(a: &[ResourceIdentity], b: &[ResourceIdentity]) -> std::cmp::Ordering {
    for (ra, rb) in a.iter().zip(b.iter()) {
        let ord = cmp_resource_identity(ra, rb);
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

fn sort_dedup_evidence_ids(ids: impl IntoIterator<Item = EvidenceId>) -> Vec<EvidenceId> {
    let set: HashSet<EvidenceId> = ids.into_iter().collect();
    let mut vec: Vec<EvidenceId> = set.into_iter().collect();
    vec.sort_by_key(|a| a.as_uuid());
    vec
}

// ---------------------------------------------------------------------------
// Public Output Structures
// ---------------------------------------------------------------------------

/// Category of an explanation reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReasonCategory {
    Exposure,
    Propagation,
    Relationship,
    Evidence,
    Uncertainty,
    Limitation,
}

impl ReasonCategory {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exposure => "EXPOSURE",
            Self::Propagation => "PROPAGATION",
            Self::Relationship => "RELATIONSHIP",
            Self::Evidence => "EVIDENCE",
            Self::Uncertainty => "UNCERTAINTY",
            Self::Limitation => "LIMITATION",
        }
    }
}

impl fmt::Display for ReasonCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A single rule-backed explanation reason.
///
/// Stable rule IDs:
/// - `EXP-TARGET-ZERO`: Zero impacted resources identified.
/// - `EXP-DIRECT`: Direct exposure at hop depth 1.
/// - `EXP-INDIRECT`: Indirect/transitive exposure at hop depth > 1.
/// - `EXP-PATH`: Propagation chain connecting target and impacted resource.
/// - `EXP-PATH-MISSING`: Impacted resource has no recorded path in `ImpactAnswer`.
/// - `EXP-REL`: Recorded relationship along an impact path.
/// - `EXP-EVIDENCE`: Resolvable supporting evidence observation(s).
/// - `EXP-EVIDENCE-MISSING`: Missing or unresolvable evidence reference.
/// - `EXP-UNKNOWN`: Relationship with `Unknown` operational state.
/// - `EXP-INCOMPLETE`: Analysis completeness is `Partial` or `Degraded`.
/// - `EXP-DIAGNOSTIC`: Diagnostic finding surfaced by the engine.
/// - `EXP-LIMITATION`: Explicit limitation from `ChangeAssessment`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplanationReason {
    pub rule_id: String,
    pub category: ReasonCategory,
    pub text: String,
}

impl ExplanationReason {
    pub fn new(
        rule_id: impl Into<String>,
        category: ReasonCategory,
        text: impl Into<String>,
    ) -> Self {
        Self {
            rule_id: rule_id.into(),
            category,
            text: text.into(),
        }
    }
}

/// Resolved or unresolved reference to an [`AnswerEvidence`] observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceReference {
    pub id: EvidenceId,
    pub resolved: bool,
    pub provider: Option<String>,
    pub collector: Option<String>,
    pub observation_type: Option<String>,
    pub observed_at: Option<String>,
}

impl EvidenceReference {
    fn from_lookup(id: EvidenceId, lookup: &HashMap<EvidenceId, &AnswerEvidence>) -> Self {
        match lookup.get(&id) {
            Some(ev) => Self {
                id,
                resolved: true,
                provider: Some(ev.source.provider.as_str().to_string()),
                collector: Some(ev.source.collector.as_str().to_string()),
                observation_type: Some(ev.observation_type.as_str().to_string()),
                observed_at: Some(ev.observed_at.to_rfc3339()),
            },
            None => Self {
                id,
                resolved: false,
                provider: None,
                collector: None,
                observation_type: None,
                observed_at: None,
            },
        }
    }
}

/// Human-readable description of a recorded relationship.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationshipExplanation {
    pub source: ResourceIdentity,
    pub target: ResourceIdentity,
    pub kind: String,
    pub category: String,
    pub state: String,
    pub description: String,
    pub evidence_ids: Vec<EvidenceId>,
}

/// Explanation of a single propagation chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropagationExplanation {
    pub depth: usize,
    pub chain: Vec<ResourceIdentity>,
    pub relationships: Vec<RelationshipExplanation>,
    pub evidence_references: Vec<EvidenceReference>,
    pub summary: String,
}

/// Structured explanation for a single impacted resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentExplanation {
    pub resource: ResourceIdentity,
    pub impact_type: String,
    pub depth: usize,
    pub summary: String,
    pub reasons: Vec<ExplanationReason>,
    pub paths: Vec<PropagationExplanation>,
    pub relationships: Vec<RelationshipExplanation>,
    pub evidence_references: Vec<EvidenceReference>,
}

/// Distinct uncertainty or limitation item separated from confirmed facts.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UncertaintyItem {
    pub rule_id: String,
    pub source: String,
    pub message: String,
}

/// Complete, structured, deterministic explanation for an [`ImpactAnswer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactExplanation {
    pub target: ResourceIdentity,
    pub change_type: Option<String>,
    pub overall_summary: String,
    pub components: Vec<ComponentExplanation>,
    pub propagations: Vec<PropagationExplanation>,
    pub supporting_evidence: Vec<EvidenceReference>,
    pub uncertainties_and_limitations: Vec<UncertaintyItem>,
}

// ---------------------------------------------------------------------------
// ExplainEngine
// ---------------------------------------------------------------------------

/// Stateless, deterministic explanation engine operating on [`ImpactAnswer`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ExplainEngine;

impl ExplainEngine {
    /// Generate a structured [`ImpactExplanation`] from an authoritative [`ImpactAnswer`].
    pub fn explain(answer: &ImpactAnswer) -> ImpactExplanation {
        let evidence_lookup: HashMap<EvidenceId, &AnswerEvidence> =
            answer.evidence.iter().map(|ev| (ev.id, ev)).collect();

        let rel_lookup: HashMap<(&ResourceIdentity, &ResourceIdentity, &str), &AnswerRelationship> =
            answer
                .relationships
                .iter()
                .map(|ar| {
                    (
                        (
                            &ar.relationship.source,
                            &ar.relationship.target,
                            ar.relationship.kind.as_str(),
                        ),
                        ar,
                    )
                })
                .collect();

        let change_type = answer
            .change_assessment
            .as_ref()
            .map(|ca| ca.change_type.as_str().to_string());

        // 1. Build propagation explanations from explanation_facts (preferred) or paths
        let mut propagations = Self::build_propagations(answer, &rel_lookup, &evidence_lookup);
        propagations.sort_by(|a, b| {
            a.depth
                .cmp(&b.depth)
                .then_with(|| cmp_chain(&a.chain, &b.chain))
        });

        // 2. Build component explanations
        let mut components: Vec<ComponentExplanation> = answer
            .impacted_resources
            .iter()
            .map(|ir| Self::explain_component(ir, answer, &propagations, &evidence_lookup))
            .collect();
        components.sort_by(|a, b| {
            a.depth
                .cmp(&b.depth)
                .then_with(|| cmp_resource_identity(&a.resource, &b.resource))
        });

        // 3. Collect all supporting evidence references canonically
        let mut all_ev_ids: HashSet<EvidenceId> = answer.evidence.iter().map(|e| e.id).collect();
        for p in &propagations {
            for er in &p.evidence_references {
                all_ev_ids.insert(er.id);
            }
        }
        let supporting_evidence: Vec<EvidenceReference> = sort_dedup_evidence_ids(all_ev_ids)
            .into_iter()
            .map(|id| EvidenceReference::from_lookup(id, &evidence_lookup))
            .collect();

        // 4. Separate uncertainties and limitations
        let uncertainties_and_limitations =
            Self::collect_uncertainties(answer, &propagations, &supporting_evidence);

        // 5. Build overall summary
        let overall_summary = Self::build_overall_summary(answer, change_type.as_deref());

        ImpactExplanation {
            target: answer.target.clone(),
            change_type,
            overall_summary,
            components,
            propagations,
            supporting_evidence,
            uncertainties_and_limitations,
        }
    }

    fn build_overall_summary(answer: &ImpactAnswer, change_type: Option<&str>) -> String {
        let op_label = change_type.unwrap_or("CHANGE");
        if answer.impacted_resources.is_empty() {
            match answer.completeness.status {
                CompletenessStatus::Complete => format!(
                    "Proposed {op_label} on '{}' ({}) has 0 potentially affected resources in the observed topology.",
                    answer.target.provider_id, answer.target.resource_type
                ),
                CompletenessStatus::Partial => format!(
                    "Proposed {op_label} on '{}' ({}) identified 0 potentially affected resources, but analysis completeness is PARTIAL; unobserved dependencies may exist.",
                    answer.target.provider_id, answer.target.resource_type
                ),
                CompletenessStatus::Degraded => format!(
                    "Proposed {op_label} on '{}' ({}) identified 0 potentially affected resources under DEGRADED completeness; absence of impact is not confirmed.",
                    answer.target.provider_id, answer.target.resource_type
                ),
            }
        } else {
            format!(
                "Proposed {op_label} on '{}' ({}) potentially affects {} resource(s) ({} direct, {} indirect) up to hop depth {}.",
                answer.target.provider_id,
                answer.target.resource_type,
                answer.summary.impacted_count,
                answer.summary.direct_count,
                answer.summary.indirect_count,
                answer.summary.max_depth
            )
        }
    }

    fn build_propagations(
        answer: &ImpactAnswer,
        rel_lookup: &HashMap<(&ResourceIdentity, &ResourceIdentity, &str), &AnswerRelationship>,
        evidence_lookup: &HashMap<EvidenceId, &AnswerEvidence>,
    ) -> Vec<PropagationExplanation> {
        if !answer.explanation_facts.is_empty() {
            answer
                .explanation_facts
                .iter()
                .map(|fact| Self::propagation_from_fact(fact, rel_lookup, evidence_lookup))
                .collect()
        } else {
            answer
                .paths
                .iter()
                .map(|path| Self::propagation_from_path(path, rel_lookup, evidence_lookup))
                .collect()
        }
    }

    fn propagation_from_fact(
        fact: &ExplanationFact,
        rel_lookup: &HashMap<(&ResourceIdentity, &ResourceIdentity, &str), &AnswerRelationship>,
        evidence_lookup: &HashMap<EvidenceId, &AnswerEvidence>,
    ) -> PropagationExplanation {
        let mut rel_expls: Vec<RelationshipExplanation> =
            Vec::with_capacity(fact.relationships.len());
        let mut ev_ids: HashSet<EvidenceId> = fact.evidence_ids.iter().copied().collect();

        for ar in &fact.relationships {
            for id in &ar.evidence_ids {
                ev_ids.insert(*id);
            }
            rel_expls.push(Self::explain_answer_relationship(ar));
        }

        // Fall back to path relationships if fact.relationships was empty
        if rel_expls.is_empty() && !fact.path.relationships.is_empty() {
            for rel in &fact.path.relationships {
                let expl = Self::explain_raw_relationship(rel, rel_lookup);
                for id in &expl.evidence_ids {
                    ev_ids.insert(*id);
                }
                rel_expls.push(expl);
            }
        }

        let evidence_references: Vec<EvidenceReference> = sort_dedup_evidence_ids(ev_ids)
            .into_iter()
            .map(|id| EvidenceReference::from_lookup(id, evidence_lookup))
            .collect();

        let summary = Self::format_chain_summary(&fact.path.resources, &rel_expls);

        PropagationExplanation {
            depth: fact.path.len(),
            chain: fact.path.resources.clone(),
            relationships: rel_expls,
            evidence_references,
            summary,
        }
    }

    fn propagation_from_path(
        path: &ImpactPath,
        rel_lookup: &HashMap<(&ResourceIdentity, &ResourceIdentity, &str), &AnswerRelationship>,
        evidence_lookup: &HashMap<EvidenceId, &AnswerEvidence>,
    ) -> PropagationExplanation {
        let mut rel_expls = Vec::with_capacity(path.relationships.len());
        let mut ev_ids = HashSet::new();

        for rel in &path.relationships {
            let expl = Self::explain_raw_relationship(rel, rel_lookup);
            for id in &expl.evidence_ids {
                ev_ids.insert(*id);
            }
            rel_expls.push(expl);
        }

        let evidence_references: Vec<EvidenceReference> = sort_dedup_evidence_ids(ev_ids)
            .into_iter()
            .map(|id| EvidenceReference::from_lookup(id, evidence_lookup))
            .collect();

        let summary = Self::format_chain_summary(&path.resources, &rel_expls);

        PropagationExplanation {
            depth: path.len(),
            chain: path.resources.clone(),
            relationships: rel_expls,
            evidence_references,
            summary,
        }
    }

    fn explain_answer_relationship(ar: &AnswerRelationship) -> RelationshipExplanation {
        let state_str = match ar.state {
            RelationshipState::Supported => "Supported",
            RelationshipState::Unknown => "Unknown",
        };
        let mut ev_ids = ar.evidence_ids.clone();
        ev_ids.sort_by_key(|a| a.as_uuid());
        ev_ids.dedup();

        let description = format!(
            "{} --[{} ({}), {}]--> {}",
            ar.relationship.source.provider_id,
            ar.relationship.kind.as_str(),
            ar.relationship.category.as_str(),
            state_str,
            ar.relationship.target.provider_id
        );

        RelationshipExplanation {
            source: ar.relationship.source.clone(),
            target: ar.relationship.target.clone(),
            kind: ar.relationship.kind.as_str().to_string(),
            category: ar.relationship.category.as_str().to_string(),
            state: state_str.to_string(),
            description,
            evidence_ids: ev_ids,
        }
    }

    fn explain_raw_relationship(
        rel: &Relationship,
        rel_lookup: &HashMap<(&ResourceIdentity, &ResourceIdentity, &str), &AnswerRelationship>,
    ) -> RelationshipExplanation {
        if let Some(ar) = rel_lookup.get(&(&rel.source, &rel.target, rel.kind.as_str())) {
            return Self::explain_answer_relationship(ar);
        }

        let description = format!(
            "{} --[{} ({}), Unknown]--> {}",
            rel.source.provider_id,
            rel.kind.as_str(),
            rel.category.as_str(),
            rel.target.provider_id
        );

        RelationshipExplanation {
            source: rel.source.clone(),
            target: rel.target.clone(),
            kind: rel.kind.as_str().to_string(),
            category: rel.category.as_str().to_string(),
            state: "Unknown".to_string(),
            description,
            evidence_ids: Vec::new(),
        }
    }

    fn format_chain_summary(
        chain: &[ResourceIdentity],
        rels: &[RelationshipExplanation],
    ) -> String {
        if chain.is_empty() {
            return "Empty propagation chain".to_string();
        }
        if rels.is_empty() {
            return chain
                .iter()
                .map(|r| r.provider_id.as_str())
                .collect::<Vec<_>>()
                .join(" -> ");
        }
        let mut parts = Vec::with_capacity(rels.len());
        for rel in rels {
            parts.push(rel.description.clone());
        }
        parts.join(" ; ")
    }

    fn explain_component(
        ir: &ImpactedResource,
        answer: &ImpactAnswer,
        all_propagations: &[PropagationExplanation],
        evidence_lookup: &HashMap<EvidenceId, &AnswerEvidence>,
    ) -> ComponentExplanation {
        let impact_type = ir
            .impact_type
            .clone()
            .unwrap_or_else(|| if ir.depth == 1 { "DIRECT" } else { "INDIRECT" }.to_string());

        let mut reasons: Vec<ExplanationReason> = Vec::new();

        // 1. Direct vs Indirect exposure reason
        if ir.depth == 1 {
            let reason_detail = ir
                .impact_reason
                .as_deref()
                .unwrap_or("directly connected to the target resource");
            reasons.push(ExplanationReason::new(
                "EXP-DIRECT",
                ReasonCategory::Exposure,
                format!(
                    "'{}' is directly exposed at hop depth 1: {}",
                    ir.resource.provider_id, reason_detail
                ),
            ));
        } else {
            let reason_detail = ir
                .impact_reason
                .as_deref()
                .unwrap_or("transitively connected to the target resource");
            reasons.push(ExplanationReason::new(
                "EXP-INDIRECT",
                ReasonCategory::Exposure,
                format!(
                    "'{}' is indirectly exposed at hop depth {}: {}",
                    ir.resource.provider_id, ir.depth, reason_detail
                ),
            ));
        }

        // 2. Match propagation paths involving this component
        let matching_paths: Vec<PropagationExplanation> = all_propagations
            .iter()
            .filter(|p| p.chain.iter().any(|r| r == &ir.resource))
            .cloned()
            .collect();

        if matching_paths.is_empty() {
            reasons.push(ExplanationReason::new(
                "EXP-PATH-MISSING",
                ReasonCategory::Uncertainty,
                format!(
                    "No explicit propagation path was recorded in ImpactAnswer for '{}'.",
                    ir.resource.provider_id
                ),
            ));
        } else {
            for p in &matching_paths {
                reasons.push(ExplanationReason::new(
                    "EXP-PATH",
                    ReasonCategory::Propagation,
                    format!("Propagation path (depth {}): {}", p.depth, p.summary),
                ));
            }
        }

        // 3. Deduplicate relevant relationships & evidence references
        let mut rel_map: BTreeMap<(String, String, String), RelationshipExplanation> =
            BTreeMap::new();
        let mut ev_ids: HashSet<EvidenceId> = HashSet::new();

        for p in &matching_paths {
            for rel in &p.relationships {
                let key = (
                    rel.source.provider_id.clone(),
                    rel.target.provider_id.clone(),
                    rel.kind.clone(),
                );
                rel_map.entry(key).or_insert_with(|| rel.clone());
            }
            for er in &p.evidence_references {
                ev_ids.insert(er.id);
            }
        }

        let mut relationships: Vec<RelationshipExplanation> = rel_map.into_values().collect();
        relationships.sort_by(cmp_relationship_expl);

        for rel in &relationships {
            reasons.push(ExplanationReason::new(
                "EXP-REL",
                ReasonCategory::Relationship,
                format!("Connected via {}", rel.description),
            ));
            if rel.state == "Unknown" {
                reasons.push(ExplanationReason::new(
                    "EXP-UNKNOWN",
                    ReasonCategory::Uncertainty,
                    format!(
                        "Relationship {} has Unknown state (not confirmed by recorded evidence).",
                        rel.description
                    ),
                ));
            }
        }

        let evidence_references: Vec<EvidenceReference> = sort_dedup_evidence_ids(ev_ids)
            .into_iter()
            .map(|id| EvidenceReference::from_lookup(id, evidence_lookup))
            .collect();

        let resolved_count = evidence_references.iter().filter(|e| e.resolved).count();
        let unresolved_count = evidence_references.len() - resolved_count;

        if resolved_count > 0 {
            reasons.push(ExplanationReason::new(
                "EXP-EVIDENCE",
                ReasonCategory::Evidence,
                format!("Supported by {resolved_count} resolved evidence observation(s)."),
            ));
        }
        if unresolved_count > 0 || evidence_references.is_empty() {
            reasons.push(ExplanationReason::new(
                "EXP-EVIDENCE-MISSING",
                ReasonCategory::Uncertainty,
                if evidence_references.is_empty() {
                    "No supporting evidence IDs are attached to paths for this component."
                        .to_string()
                } else {
                    format!(
                        "{unresolved_count} cited evidence ID(s) could not be resolved in ImpactAnswer.evidence."
                    )
                },
            ));
        }

        if answer.completeness.status != CompletenessStatus::Complete {
            reasons.push(ExplanationReason::new(
                "EXP-INCOMPLETE",
                ReasonCategory::Uncertainty,
                format!(
                    "Analysis completeness is {}; additional unobserved paths may exist.",
                    answer.completeness.status.as_str()
                ),
            ));
        }

        let summary = format!(
            "'{}' ({}) is potentially {} at hop depth {} ({} path(s), {} resolved evidence record(s)).",
            ir.resource.provider_id,
            ir.resource.resource_type,
            if ir.depth == 1 {
                "directly affected"
            } else {
                "indirectly affected"
            },
            ir.depth,
            matching_paths.len(),
            resolved_count
        );

        ComponentExplanation {
            resource: ir.resource.clone(),
            impact_type,
            depth: ir.depth,
            summary,
            reasons,
            paths: matching_paths,
            relationships,
            evidence_references,
        }
    }

    fn collect_uncertainties(
        answer: &ImpactAnswer,
        propagations: &[PropagationExplanation],
        supporting_evidence: &[EvidenceReference],
    ) -> Vec<UncertaintyItem> {
        let mut items: BTreeSet<UncertaintyItem> = BTreeSet::new();

        if answer.completeness.status != CompletenessStatus::Complete {
            if answer.completeness.reasons.is_empty() {
                items.insert(UncertaintyItem {
                    rule_id: "EXP-INCOMPLETE".to_string(),
                    source: "COMPLETENESS".to_string(),
                    message: format!(
                        "Analysis completeness is {}.",
                        answer.completeness.status.as_str()
                    ),
                });
            } else {
                for r in &answer.completeness.reasons {
                    items.insert(UncertaintyItem {
                        rule_id: "EXP-INCOMPLETE".to_string(),
                        source: "COMPLETENESS".to_string(),
                        message: format!("[{}] {}", answer.completeness.status.as_str(), r),
                    });
                }
            }
        }

        for diag in &answer.diagnostics {
            items.insert(UncertaintyItem {
                rule_id: "EXP-DIAGNOSTIC".to_string(),
                source: format!("DIAGNOSTIC:{}", diag.code),
                message: format!("[{}] {}", diag.severity.as_str(), diag.message),
            });
        }

        for ar in &answer.relationships {
            if ar.state == RelationshipState::Unknown {
                items.insert(UncertaintyItem {
                    rule_id: "EXP-UNKNOWN".to_string(),
                    source: "RELATIONSHIP_STATE".to_string(),
                    message: format!(
                        "Relationship {} --[{}]--> {} has Unknown operational state.",
                        ar.relationship.source.provider_id,
                        ar.relationship.kind.as_str(),
                        ar.relationship.target.provider_id
                    ),
                });
            }
        }

        let unresolved_ids: Vec<_> = supporting_evidence
            .iter()
            .filter(|e| !e.resolved)
            .map(|e| e.id.to_string())
            .collect();
        if !unresolved_ids.is_empty() {
            items.insert(UncertaintyItem {
                rule_id: "EXP-EVIDENCE-MISSING".to_string(),
                source: "EVIDENCE_RESOLUTION".to_string(),
                message: format!(
                    "{} cited evidence ID(s) could not be resolved in ImpactAnswer.evidence: {}",
                    unresolved_ids.len(),
                    unresolved_ids.join(", ")
                ),
            });
        }

        if !answer.impacted_resources.is_empty() && propagations.is_empty() {
            items.insert(UncertaintyItem {
                rule_id: "EXP-PATH-MISSING".to_string(),
                source: "PROPAGATION".to_string(),
                message: "Impacted resources were reported without recorded propagation paths."
                    .to_string(),
            });
        }

        if let Some(ref ca) = answer.change_assessment {
            for lim in &ca.limitations {
                items.insert(UncertaintyItem {
                    rule_id: "EXP-LIMITATION".to_string(),
                    source: "CHANGE_LIMITATION".to_string(),
                    message: lim.clone(),
                });
            }
        }

        items.into_iter().collect()
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::answer::ImpactSummary;
    use crate::diagnostic::{diagnostic_code, Diagnostic, DiagnosticRelevance, DiagnosticSeverity};
    use crate::evidence::{CollectorId, EvidenceSource, ObservationType};
    use crate::impact::{ChangeAssessment, ChangeType};
    use crate::relationship::RelationshipKind;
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
            EvidenceSource::new(
                Provider::new("internal"),
                CollectorId::new("test-collector"),
            ),
            Utc::now(),
            ObservationType::new("RUNTIME_CONNECTION"),
        )
    }

    fn base_answer(
        target: ResourceIdentity,
        impacted: Vec<ImpactedResource>,
        change_type: Option<ChangeType>,
        completeness: crate::diagnostic::AnalysisCompleteness,
    ) -> ImpactAnswer {
        let direct = impacted.iter().filter(|i| i.depth == 1).count();
        let indirect = impacted.iter().filter(|i| i.depth > 1).count();
        let max_depth = impacted.iter().map(|i| i.depth).max().unwrap_or(0);
        let ca = change_type.map(|ct| ChangeAssessment {
            change_type: ct,
            impact_nature: "POTENTIAL_IMPACT".to_string(),
            assumptions: vec!["Assumes no fallback".to_string()],
            limitations: vec!["Does not evaluate circuit breakers".to_string()],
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

    #[test]
    fn test_1_zero_impacted_resources() {
        let answer = base_answer(
            res("leaf-svc"),
            Vec::new(),
            Some(ChangeType::Delete),
            crate::diagnostic::AnalysisCompleteness::complete(),
        );
        let expl = ExplainEngine::explain(&answer);
        assert!(expl.components.is_empty());
        assert!(expl.propagations.is_empty());
        assert!(expl.overall_summary.contains("0 potentially affected"));
        // Limitation from ChangeAssessment is preserved separately
        assert!(expl
            .uncertainties_and_limitations
            .iter()
            .any(|u| u.rule_id == "EXP-LIMITATION"));
    }

    #[test]
    fn test_2_one_direct_impact() {
        let target = res("auth-db");
        let caller = res("auth-api");
        let ev_id = EvidenceId::new();
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::READS_FROM);
        let ar = AnswerRelationship::new(rel.clone(), RelationshipState::Supported, vec![ev_id]);
        let path = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(
                caller.clone(),
                1,
                "DIRECT",
                "Direct data consumer via READS_FROM",
            )],
            Some(ChangeType::Delete),
            crate::diagnostic::AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar.clone()];
        answer.paths = vec![path.clone()];
        answer.evidence = vec![make_evidence(ev_id)];
        answer.explanation_facts = vec![ExplanationFact::new(path, vec![ar], vec![ev_id])];

        let expl = ExplainEngine::explain(&answer);
        assert_eq!(expl.components.len(), 1);
        let comp = &expl.components[0];
        assert_eq!(comp.resource, caller);
        assert_eq!(comp.impact_type, "DIRECT");
        assert_eq!(comp.depth, 1);
        assert!(comp.reasons.iter().any(|r| r.rule_id == "EXP-DIRECT"));
        assert!(comp.reasons.iter().any(|r| r.rule_id == "EXP-PATH"));
        assert!(comp.reasons.iter().any(|r| r.rule_id == "EXP-REL"));
        assert!(comp.reasons.iter().any(|r| r.rule_id == "EXP-EVIDENCE"));
        assert_eq!(comp.evidence_references.len(), 1);
        assert!(comp.evidence_references[0].resolved);
    }

    #[test]
    fn test_3_one_indirect_impact() {
        let target = res("db");
        let mid = res("orders-svc");
        let top = res("gateway");
        let ev1 = EvidenceId::new();
        let ev2 = EvidenceId::new();
        let r1 = Relationship::new(mid.clone(), target.clone(), RelationshipKind::CALLS);
        let r2 = Relationship::new(top.clone(), mid.clone(), RelationshipKind::CALLS);
        let ar1 = AnswerRelationship::new(r1.clone(), RelationshipState::Supported, vec![ev1]);
        let ar2 = AnswerRelationship::new(r2.clone(), RelationshipState::Supported, vec![ev2]);

        let path_direct = ImpactPath::new(vec![mid.clone(), target.clone()], vec![r1.clone()]);
        let path_indirect =
            ImpactPath::new(vec![top.clone(), mid.clone(), target.clone()], vec![r2, r1]);

        let mut answer = base_answer(
            target,
            vec![
                ImpactedResource::with_details(mid, 1, "DIRECT", "Direct caller"),
                ImpactedResource::with_details(top.clone(), 2, "INDIRECT", "Transitive caller"),
            ],
            Some(ChangeType::Delete),
            crate::diagnostic::AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar1.clone(), ar2.clone()];
        answer.paths = vec![path_direct.clone(), path_indirect.clone()];
        answer.evidence = vec![make_evidence(ev1), make_evidence(ev2)];
        answer.explanation_facts = vec![
            ExplanationFact::new(path_direct, vec![ar1.clone()], vec![ev1]),
            ExplanationFact::new(path_indirect, vec![ar2, ar1], vec![ev1, ev2]),
        ];

        let expl = ExplainEngine::explain(&answer);
        assert_eq!(expl.components.len(), 2);
        let top_expl = expl.components.iter().find(|c| c.resource == top).unwrap();
        assert_eq!(top_expl.impact_type, "INDIRECT");
        assert_eq!(top_expl.depth, 2);
        assert!(top_expl.reasons.iter().any(|r| r.rule_id == "EXP-INDIRECT"));
        assert!(top_expl.summary.contains("indirectly affected"));
    }

    #[test]
    fn test_4_multiple_propagation_paths() {
        let target = res("shared-db");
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
                caller, 1, "DIRECT", "Caller",
            )],
            Some(ChangeType::Delete),
            crate::diagnostic::AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar1.clone(), ar2.clone()];
        answer.paths = vec![p1.clone(), p2.clone()];
        answer.evidence = vec![make_evidence(ev1), make_evidence(ev2)];
        answer.explanation_facts = vec![
            ExplanationFact::new(p1, vec![ar1], vec![ev1]),
            ExplanationFact::new(p2, vec![ar2], vec![ev2]),
        ];

        let expl = ExplainEngine::explain(&answer);
        assert_eq!(expl.propagations.len(), 2);
        assert_eq!(expl.components[0].paths.len(), 2);
        assert_eq!(expl.components[0].relationships.len(), 2);
    }

    #[test]
    fn test_5_missing_evidence_ids() {
        let target = res("db");
        let caller = res("api");
        let missing_ev = EvidenceId::new();
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let ar =
            AnswerRelationship::new(rel.clone(), RelationshipState::Supported, vec![missing_ev]);
        let path = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(
                caller, 1, "DIRECT", "Caller",
            )],
            Some(ChangeType::Update),
            crate::diagnostic::AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar.clone()];
        answer.paths = vec![path.clone()];
        // answer.evidence is intentionally empty
        answer.explanation_facts = vec![ExplanationFact::new(path, vec![ar], vec![missing_ev])];

        let expl = ExplainEngine::explain(&answer);
        let comp = &expl.components[0];
        assert_eq!(comp.evidence_references.len(), 1);
        assert!(!comp.evidence_references[0].resolved);
        assert!(comp
            .reasons
            .iter()
            .any(|r| r.rule_id == "EXP-EVIDENCE-MISSING"));
        assert!(expl
            .uncertainties_and_limitations
            .iter()
            .any(|u| u.rule_id == "EXP-EVIDENCE-MISSING"));
    }

    #[test]
    fn test_6_unknown_relationship_states() {
        let target = res("db");
        let caller = res("api");
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::DEPENDS_ON);
        let ar = AnswerRelationship::new(rel.clone(), RelationshipState::Unknown, Vec::new());
        let path = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(caller, 1, "DIRECT", "Dep")],
            Some(ChangeType::Delete),
            crate::diagnostic::AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar.clone()];
        answer.paths = vec![path.clone()];
        answer.explanation_facts = vec![ExplanationFact::new(path, vec![ar], Vec::new())];

        let expl = ExplainEngine::explain(&answer);
        assert_eq!(expl.components[0].relationships[0].state, "Unknown");
        assert!(expl.components[0]
            .reasons
            .iter()
            .any(|r| r.rule_id == "EXP-UNKNOWN"));
        assert!(expl
            .uncertainties_and_limitations
            .iter()
            .any(|u| u.rule_id == "EXP-UNKNOWN"));
    }

    #[test]
    fn test_7_partial_completeness() {
        let mut answer = base_answer(
            res("svc"),
            Vec::new(),
            Some(ChangeType::Scale),
            crate::diagnostic::AnalysisCompleteness::partial(vec![
                "EndpointSlice scope incomplete".into(),
            ]),
        );
        answer.diagnostics.push(Diagnostic {
            code: diagnostic_code::UNRESOLVED_REFERENCE.to_string(),
            severity: DiagnosticSeverity::Warning,
            message: "Reference to external endpoint unresolved".to_string(),
            target: Some(res("svc")),
            referenced_resource: None,
            unresolved_endpoint: None,
            scope: None,
            supporting_evidence_ids: Vec::new(),
            relevance: DiagnosticRelevance::Target,
            completeness_impact: CompletenessStatus::Partial,
            first_observed_at: None,
            last_observed_at: None,
        });

        let expl = ExplainEngine::explain(&answer);
        assert!(expl.overall_summary.contains("PARTIAL"));
        assert!(expl
            .uncertainties_and_limitations
            .iter()
            .any(|u| u.rule_id == "EXP-INCOMPLETE"));
        assert!(expl
            .uncertainties_and_limitations
            .iter()
            .any(|u| u.rule_id == "EXP-DIAGNOSTIC"));
    }

    #[test]
    fn test_8_degraded_completeness() {
        let answer = base_answer(
            res("unobserved-svc"),
            Vec::new(),
            Some(ChangeType::Delete),
            crate::diagnostic::AnalysisCompleteness::degraded(vec!["Target unobserved".into()]),
        );
        let expl = ExplainEngine::explain(&answer);
        assert!(expl.overall_summary.contains("DEGRADED"));
        assert!(expl
            .uncertainties_and_limitations
            .iter()
            .any(|u| u.rule_id == "EXP-INCOMPLETE" && u.message.contains("DEGRADED")));
    }

    #[test]
    fn test_9_empty_paths() {
        let answer = base_answer(
            res("target"),
            vec![ImpactedResource::with_details(
                res("orphan-impact"),
                1,
                "DIRECT",
                "Reported without path",
            )],
            Some(ChangeType::Delete),
            crate::diagnostic::AnalysisCompleteness::complete(),
        );
        let expl = ExplainEngine::explain(&answer);
        assert!(expl.propagations.is_empty());
        assert!(expl.components[0]
            .reasons
            .iter()
            .any(|r| r.rule_id == "EXP-PATH-MISSING"));
        assert!(expl
            .uncertainties_and_limitations
            .iter()
            .any(|u| u.rule_id == "EXP-PATH-MISSING"));
    }

    #[test]
    fn test_10_deterministic_output_ordering() {
        let target = res("target");
        let answer = base_answer(
            target,
            vec![
                ImpactedResource::with_details(res("svc-z"), 2, "INDIRECT", "d2"),
                ImpactedResource::with_details(res("svc-b"), 1, "DIRECT", "d1"),
                ImpactedResource::with_details(res("svc-a"), 1, "DIRECT", "d1"),
            ],
            Some(ChangeType::Delete),
            crate::diagnostic::AnalysisCompleteness::complete(),
        );

        let e1 = ExplainEngine::explain(&answer);
        let e2 = ExplainEngine::explain(&answer);
        assert_eq!(e1, e2);
        assert_eq!(e1.components[0].resource, res("svc-a"));
        assert_eq!(e1.components[1].resource, res("svc-b"));
        assert_eq!(e1.components[2].resource, res("svc-z"));
    }

    #[test]
    fn test_11_facts_vs_limitations_separation() {
        let target = res("target");
        let caller = res("caller");
        let ev = EvidenceId::new();
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let ar = AnswerRelationship::new(rel.clone(), RelationshipState::Supported, vec![ev]);
        let path = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(
                caller, 1, "DIRECT", "Caller",
            )],
            Some(ChangeType::Delete),
            crate::diagnostic::AnalysisCompleteness::partial(vec!["Partial scope".into()]),
        );
        answer.relationships = vec![ar.clone()];
        answer.paths = vec![path.clone()];
        answer.evidence = vec![make_evidence(ev)];
        answer.explanation_facts = vec![ExplanationFact::new(path, vec![ar], vec![ev])];

        let expl = ExplainEngine::explain(&answer);
        let comp = &expl.components[0];

        // Confirmed facts have Exposure/Propagation/Relationship/Evidence categories
        assert!(comp
            .reasons
            .iter()
            .any(|r| r.category == ReasonCategory::Exposure));
        assert!(comp
            .reasons
            .iter()
            .any(|r| r.category == ReasonCategory::Evidence));
        // Uncertainties are explicitly categorized as Uncertainty
        assert!(comp
            .reasons
            .iter()
            .any(|r| r.category == ReasonCategory::Uncertainty));
        // Top-level uncertainties_and_limitations separates limitations and completeness gaps
        assert!(expl
            .uncertainties_and_limitations
            .iter()
            .any(|u| u.source == "COMPLETENESS"));
        assert!(expl
            .uncertainties_and_limitations
            .iter()
            .any(|u| u.source == "CHANGE_LIMITATION"));
    }

    #[test]
    fn test_12_no_fabricated_dependency_semantics_or_guarantees() {
        let target = res("db");
        let caller = res("api");
        let ev = EvidenceId::new();
        let rel = Relationship::new(caller.clone(), target.clone(), RelationshipKind::CALLS);
        let ar = AnswerRelationship::new(rel.clone(), RelationshipState::Supported, vec![ev]);
        let path = ImpactPath::new(vec![caller.clone(), target.clone()], vec![rel]);

        let mut answer = base_answer(
            target,
            vec![ImpactedResource::with_details(
                caller, 1, "DIRECT", "Caller",
            )],
            Some(ChangeType::Delete),
            crate::diagnostic::AnalysisCompleteness::complete(),
        );
        answer.relationships = vec![ar.clone()];
        answer.paths = vec![path.clone()];
        answer.evidence = vec![make_evidence(ev)];
        answer.explanation_facts = vec![ExplanationFact::new(path, vec![ar], vec![ev])];

        let expl = ExplainEngine::explain(&answer);
        let serialized = serde_json::to_string(&expl).unwrap();

        // Must never claim guaranteed failure or fabricate Hard/Soft dependency types
        assert!(!serialized.contains("definitely break"));
        assert!(!serialized.contains("guaranteed to fail"));
        assert!(!serialized.contains("Hard dependency"));
        assert!(!serialized.contains("Soft dependency"));
    }
}

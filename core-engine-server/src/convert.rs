//! Conversion between protobuf transport types and authoritative domain models.
//!
//! Preserves strict separation of concerns:
//! - Domain models remain authoritative and contain all domain invariants.
//! - Proto models are plain data transfer containers.
//! - All validation errors on malformed network input return `tonic::Status::invalid_argument`.

use chrono::{DateTime, Utc};
use tonic::Status;
use wb_core_engine::confidence::{AnalysisConfidence, ConfidenceFactor, ConfidenceLevel};
use wb_core_engine::evidence::{
    CollectorId, Evidence, EvidenceId, EvidenceSource, ObservationType,
};
use wb_core_engine::explain::{
    ComponentExplanation, EvidenceReference, ExplanationReason, ImpactExplanation,
    PropagationExplanation, ReasonCategory, RelationshipExplanation, UncertaintyItem,
};
use wb_core_engine::output::{
    AnalysisMetadata, AnalysisOutput, AssemblyWarning, OutputStatus, OutputSummary,
};
use wb_core_engine::recommendations::{
    EngineeringRecommendation, RecommendationCategory, RecommendationEvidence,
    RecommendationPriority, RecommendationSet, RecommendationTrigger,
};
use wb_core_engine::relationship::Relationship;
use wb_core_engine::resource::{Provider, ResourceIdentity, ResourceKind};
use wb_core_engine::risk::{BlastRadiusRisk, ComponentRisk, RiskFactor, RiskLevel};
use wb_core_engine::{DiscoveredRelationship, DiscoveryResult};
use wb_core_proto::core_v1 as proto;

/// Convert a protobuf `ResourceIdentity` into the domain `ResourceIdentity`.
pub fn proto_to_resource_identity(p: proto::ResourceIdentity) -> Result<ResourceIdentity, Status> {
    if p.provider.trim().is_empty() {
        return Err(Status::invalid_argument(
            "resource_identity.provider cannot be empty",
        ));
    }
    if p.resource_type.trim().is_empty() {
        return Err(Status::invalid_argument(
            "resource_identity.resource_type cannot be empty",
        ));
    }
    if p.provider_id.trim().is_empty() {
        return Err(Status::invalid_argument(
            "resource_identity.provider_id cannot be empty",
        ));
    }

    Ok(ResourceIdentity::new(
        Provider::new(p.provider),
        ResourceKind::new(p.resource_type),
        p.provider_id,
    ))
}

/// Convert a protobuf `EvidenceSource` into the domain `EvidenceSource`.
pub fn proto_to_evidence_source(p: proto::EvidenceSource) -> Result<EvidenceSource, Status> {
    if p.provider.trim().is_empty() {
        return Err(Status::invalid_argument(
            "evidence.source.provider cannot be empty",
        ));
    }
    if p.collector.trim().is_empty() {
        return Err(Status::invalid_argument(
            "evidence.source.collector cannot be empty",
        ));
    }

    Ok(EvidenceSource::new(
        Provider::new(p.provider),
        CollectorId::new(p.collector),
    ))
}

/// Convert a protobuf `Evidence` message into the authoritative domain `Evidence`.
pub fn proto_to_evidence(p: proto::Evidence) -> Result<Evidence, Status> {
    // 1. EvidenceId (validate UUID format)
    let evidence_id: EvidenceId = serde_json::from_str(&format!("\"{}\"", p.id)).map_err(|e| {
        Status::invalid_argument(format!(
            "malformed evidence id '{}': must be a valid UUID ({})",
            p.id, e
        ))
    })?;

    // 2. Source (required)
    let source_proto = p
        .source
        .ok_or_else(|| Status::invalid_argument("missing required field: evidence.source"))?;
    let source = proto_to_evidence_source(source_proto)?;

    // 3. ObservedAt (RFC 3339 format)
    let observed_at = DateTime::parse_from_rfc3339(&p.observed_at)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| {
            Status::invalid_argument(format!(
                "malformed observed_at timestamp '{}': expected RFC 3339 format ({})",
                p.observed_at, e
            ))
        })?;

    // 4. ObservationType
    if p.observation_type.trim().is_empty() {
        return Err(Status::invalid_argument(
            "evidence.observation_type cannot be empty",
        ));
    }
    let observation_type = ObservationType::new(p.observation_type);

    // 5. Subject (required)
    let subject_proto = p
        .subject
        .ok_or_else(|| Status::invalid_argument("missing required field: evidence.subject"))?;
    let subject = proto_to_resource_identity(subject_proto)?;

    // 6. Data payload (valid JSON bytes required)
    if p.data.is_empty() {
        return Err(Status::invalid_argument(
            "evidence.data cannot be empty: expected valid JSON payload",
        ));
    }
    let data: serde_json::Value = serde_json::from_slice(&p.data)
        .map_err(|e| Status::invalid_argument(format!("malformed evidence data JSON: {}", e)))?;

    Ok(Evidence {
        id: evidence_id,
        source,
        observed_at,
        observation_type,
        subject,
        data,
    })
}

/// Convert a domain `ResourceIdentity` to protobuf.
pub fn resource_identity_to_proto(identity: &ResourceIdentity) -> proto::ResourceIdentity {
    proto::ResourceIdentity {
        provider: identity.provider.as_str().to_string(),
        resource_type: identity.resource_type.as_str().to_string(),
        provider_id: identity.provider_id.clone(),
    }
}

/// Convert a domain `Relationship` to protobuf.
pub fn relationship_to_proto(rel: &Relationship) -> proto::Relationship {
    proto::Relationship {
        source: Some(resource_identity_to_proto(&rel.source)),
        target: Some(resource_identity_to_proto(&rel.target)),
        kind: rel.kind.as_str().to_string(),
        category: rel.category.as_str().to_string(),
    }
}

/// Convert a protobuf `Relationship` to domain `Relationship`.
pub fn proto_to_relationship(p: proto::Relationship) -> Result<Relationship, Status> {
    let source_proto = p
        .source
        .ok_or_else(|| Status::invalid_argument("missing required field: relationship.source"))?;
    let source = proto_to_resource_identity(source_proto)?;

    let target_proto = p
        .target
        .ok_or_else(|| Status::invalid_argument("missing required field: relationship.target"))?;
    let target = proto_to_resource_identity(target_proto)?;

    let kind_str = p.kind.trim();
    if kind_str.is_empty() {
        return Err(Status::invalid_argument(
            "relationship.kind cannot be empty",
        ));
    }
    let kind_upper = kind_str.to_ascii_uppercase();
    let canonical_cat = match kind_upper.as_str() {
        "DEPENDS_ON" => Some(wb_core_engine::relationship::RelationshipCategory::Dependency),
        "CALLS" => Some(wb_core_engine::relationship::RelationshipCategory::Invocation),
        "READS_FROM" => Some(wb_core_engine::relationship::RelationshipCategory::DataFlow),
        "WRITES_TO" => Some(wb_core_engine::relationship::RelationshipCategory::DataFlow),
        "OWNS" => Some(wb_core_engine::relationship::RelationshipCategory::Ownership),
        "RUNS_ON" => Some(wb_core_engine::relationship::RelationshipCategory::Placement),
        "AUTHORIZES" => Some(wb_core_engine::relationship::RelationshipCategory::Authorization),
        "ROUTES_TO" => Some(wb_core_engine::relationship::RelationshipCategory::Network),
        _ => None,
    };

    let kind = if canonical_cat.is_some() {
        wb_core_engine::relationship::RelationshipKind::new(kind_upper)
    } else {
        wb_core_engine::relationship::RelationshipKind::new(kind_str)
    };

    let category_opt = match p.category.trim().to_lowercase().as_str() {
        "dependency" => Some(wb_core_engine::relationship::RelationshipCategory::Dependency),
        "dataflow" => Some(wb_core_engine::relationship::RelationshipCategory::DataFlow),
        "invocation" => Some(wb_core_engine::relationship::RelationshipCategory::Invocation),
        "authorization" => Some(wb_core_engine::relationship::RelationshipCategory::Authorization),
        "ownership" => Some(wb_core_engine::relationship::RelationshipCategory::Ownership),
        "placement" => Some(wb_core_engine::relationship::RelationshipCategory::Placement),
        "network" => Some(wb_core_engine::relationship::RelationshipCategory::Network),
        _ => None,
    };

    let effective_cat = category_opt.or(canonical_cat);

    if let Some(canonical) = kind.category() {
        if let Some(cat) = category_opt {
            if cat != canonical {
                return Err(Status::invalid_argument(format!(
                    "relationship kind '{}' requires category '{:?}', but '{:?}' was provided",
                    kind, canonical, cat
                )));
            }
        }
        Ok(Relationship::new(source, target, kind))
    } else if let Some(cat) = effective_cat {
        Ok(Relationship::with_category(source, target, kind, cat))
    } else {
        Err(Status::invalid_argument(format!(
            "relationship kind '{}' has no canonical category; valid category must be provided",
            kind
        )))
    }
}

/// Convert a protobuf `RelationshipEvidence` to domain `Relationship` and evidence IDs.
pub fn proto_to_relationship_evidence(
    p: proto::RelationshipEvidence,
) -> Result<(Relationship, Vec<wb_core_engine::evidence::EvidenceId>), Status> {
    let rel_proto = p.relationship.ok_or_else(|| {
        Status::invalid_argument("missing required field: relationship_evidence.relationship")
    })?;
    let rel = proto_to_relationship(rel_proto)?;

    let mut evidence_ids = Vec::with_capacity(p.evidence_ids.len());
    for id_str in p.evidence_ids {
        let ev_id: wb_core_engine::evidence::EvidenceId =
            serde_json::from_str(&format!("\"{}\"", id_str)).map_err(|e| {
                Status::invalid_argument(format!("malformed evidence id '{}': {}", id_str, e))
            })?;
        evidence_ids.push(ev_id);
    }

    Ok((rel, evidence_ids))
}

/// Convert a domain `DiscoveredRelationship` to protobuf.
pub fn discovered_relationship_to_proto(
    dr: &DiscoveredRelationship,
) -> proto::DiscoveredRelationship {
    proto::DiscoveredRelationship {
        relationship: Some(relationship_to_proto(&dr.relationship)),
        supporting_evidence_ids: dr
            .supporting_evidence
            .iter()
            .map(|id| id.to_string())
            .collect(),
    }
}

/// Convert a domain `DiscoveryResult` to protobuf `DiscoveryResult`.
pub fn discovery_result_to_proto(res: DiscoveryResult) -> proto::DiscoveryResult {
    let outcome = match res {
        DiscoveryResult::Discovered(dr) => {
            proto::discovery_result::Outcome::Discovered(discovered_relationship_to_proto(&dr))
        }
        DiscoveryResult::Insufficient => {
            proto::discovery_result::Outcome::Insufficient(proto::Insufficient {})
        }
        DiscoveryResult::Conflict { description } => {
            proto::discovery_result::Outcome::Conflict(proto::Conflict { description })
        }
        DiscoveryResult::Invalid { description } => {
            proto::discovery_result::Outcome::Invalid(proto::Invalid { description })
        }
    };

    proto::DiscoveryResult {
        outcome: Some(outcome),
    }
}

// ---------------------------------------------------------------------------
// Answer Engine Conversions
// ---------------------------------------------------------------------------

use wb_core_engine::answer::{
    AnswerEvidence, AnswerRelationship, AnswerRequest, ExplanationFact, ImpactAnswer, ImpactPath,
    ImpactSummary,
};
use wb_core_engine::impact::{ChangeAssessment, ChangeType, ProposedChange};
use wb_core_engine::traversal::TraversalDirection;
use wb_core_engine::ImpactedResource;

/// Convert a protobuf `AnalyzeImpactRequest` into the domain `AnswerRequest`.
pub fn proto_to_answer_request(p: proto::AnalyzeImpactRequest) -> Result<AnswerRequest, Status> {
    let target_proto = p
        .target
        .ok_or_else(|| Status::invalid_argument("missing required field: target"))?;
    let target = proto_to_resource_identity(target_proto)?;

    let direction = match p.direction.trim().to_lowercase().as_str() {
        "incoming" => TraversalDirection::Incoming,
        "outgoing" => TraversalDirection::Outgoing,
        other => {
            return Err(Status::invalid_argument(format!(
                "invalid traversal direction '{}': must be 'incoming' or 'outgoing'",
                other
            )));
        }
    };

    if p.max_depth == 0 {
        return Err(Status::invalid_argument("max_depth must be greater than 0"));
    }

    let proposed_change = if let Some(pc) = p.proposed_change {
        if pc.change_type == proto::ChangeType::Unspecified as i32 {
            return Err(Status::invalid_argument(
                "proposed_change.change_type cannot be unspecified when proposed_change is provided",
            ));
        }
        let change_type = match proto::ChangeType::try_from(pc.change_type) {
            Ok(proto::ChangeType::Delete) => ChangeType::Delete,
            Ok(proto::ChangeType::Update) => ChangeType::Update,
            Ok(proto::ChangeType::Scale) => ChangeType::Scale,
            Ok(proto::ChangeType::Replace) => ChangeType::Replace,
            _ => {
                return Err(Status::invalid_argument(format!(
                    "unsupported change_type value: {}",
                    pc.change_type
                )));
            }
        };
        let details = if pc.details.trim().is_empty() {
            None
        } else {
            Some(pc.details)
        };
        Some(ProposedChange {
            change_type,
            details,
            version_transition: None,
        })
    } else {
        None
    };

    let mut answer_req = AnswerRequest::new(target, direction, p.max_depth as usize);
    answer_req.proposed_change = proposed_change;
    Ok(answer_req)
}

/// Convert domain `ImpactSummary` to protobuf `ImpactSummary`.
pub fn impact_summary_to_proto(s: &ImpactSummary) -> proto::ImpactSummary {
    proto::ImpactSummary {
        impacted_count: s.impacted_count as u32,
        direct_count: s.direct_count as u32,
        indirect_count: s.indirect_count as u32,
        max_depth: s.max_depth as u32,
    }
}

/// Convert domain `ImpactedResource` to protobuf `ImpactedResource`.
pub fn impacted_resource_to_proto(r: &ImpactedResource) -> proto::ImpactedResource {
    proto::ImpactedResource {
        resource: Some(resource_identity_to_proto(&r.resource)),
        depth: r.depth as u32,
        impact_type: r.impact_type.clone().unwrap_or_default(),
        impact_reason: r.impact_reason.clone().unwrap_or_default(),
    }
}

/// Convert domain `AnswerRelationship` to protobuf `AnswerRelationship`.
pub fn answer_relationship_to_proto(ar: &AnswerRelationship) -> proto::AnswerRelationship {
    proto::AnswerRelationship {
        relationship: Some(relationship_to_proto(&ar.relationship)),
        state: ar.state.as_str().to_string(),
        evidence_ids: ar.evidence_ids.iter().map(|id| id.to_string()).collect(),
    }
}

/// Convert domain `ImpactPath` to protobuf `ImpactPath`.
pub fn impact_path_to_proto(p: &ImpactPath) -> proto::ImpactPath {
    proto::ImpactPath {
        resources: p.resources.iter().map(resource_identity_to_proto).collect(),
        relationships: p.relationships.iter().map(relationship_to_proto).collect(),
    }
}

/// Convert domain `AnswerEvidence` to protobuf `AnswerEvidence`.
pub fn answer_evidence_to_proto(e: &AnswerEvidence) -> proto::AnswerEvidence {
    proto::AnswerEvidence {
        id: e.id.to_string(),
        source: Some(proto::EvidenceSource {
            provider: e.source.provider.as_str().to_string(),
            collector: e.source.collector.as_str().to_string(),
        }),
        observed_at: e.observed_at.to_rfc3339(),
        observation_type: e.observation_type.as_str().to_string(),
    }
}

/// Convert domain `ExplanationFact` to protobuf `ExplanationFact`.
pub fn explanation_fact_to_proto(f: &ExplanationFact) -> proto::ExplanationFact {
    proto::ExplanationFact {
        path: Some(impact_path_to_proto(&f.path)),
        relationships: f
            .relationships
            .iter()
            .map(answer_relationship_to_proto)
            .collect(),
        evidence_ids: f.evidence_ids.iter().map(|id| id.to_string()).collect(),
    }
}

/// Convert domain `ChangeAssessment` to protobuf `ChangeAssessment`.
pub fn change_assessment_to_proto(ca: &ChangeAssessment) -> proto::ChangeAssessment {
    let ct = match ca.change_type {
        ChangeType::Delete => proto::ChangeType::Delete,
        ChangeType::Update => proto::ChangeType::Update,
        ChangeType::Scale => proto::ChangeType::Scale,
        ChangeType::Replace => proto::ChangeType::Replace,
    };
    proto::ChangeAssessment {
        change_type: ct as i32,
        impact_nature: ca.impact_nature.clone(),
        assumptions: ca.assumptions.clone(),
        limitations: ca.limitations.clone(),
    }
}

/// Convert domain `AnalysisCompleteness` to protobuf `AnalysisCompleteness`.
pub fn completeness_to_proto(
    c: &wb_core_engine::diagnostic::AnalysisCompleteness,
) -> proto::AnalysisCompleteness {
    let status = match c.status {
        wb_core_engine::diagnostic::CompletenessStatus::Complete => {
            proto::CompletenessStatus::Complete as i32
        }
        wb_core_engine::diagnostic::CompletenessStatus::Partial => {
            proto::CompletenessStatus::Partial as i32
        }
        wb_core_engine::diagnostic::CompletenessStatus::Degraded => {
            proto::CompletenessStatus::Degraded as i32
        }
    };
    proto::AnalysisCompleteness {
        is_complete: c.is_complete,
        status,
        reasons: c.reasons.clone(),
    }
}

/// Convert domain `Diagnostic` to protobuf `DiagnosticItem`.
pub fn diagnostic_to_proto(d: &wb_core_engine::diagnostic::Diagnostic) -> proto::DiagnosticItem {
    let severity = match d.severity {
        wb_core_engine::diagnostic::DiagnosticSeverity::Info => {
            proto::DiagnosticSeverity::Info as i32
        }
        wb_core_engine::diagnostic::DiagnosticSeverity::Warning => {
            proto::DiagnosticSeverity::Warning as i32
        }
        wb_core_engine::diagnostic::DiagnosticSeverity::Error => {
            proto::DiagnosticSeverity::Error as i32
        }
    };
    let relevance = match d.relevance {
        wb_core_engine::diagnostic::DiagnosticRelevance::Target => {
            proto::DiagnosticRelevance::Target as i32
        }
        wb_core_engine::diagnostic::DiagnosticRelevance::BlastRadius => {
            proto::DiagnosticRelevance::BlastRadius as i32
        }
        wb_core_engine::diagnostic::DiagnosticRelevance::Workspace => {
            proto::DiagnosticRelevance::Workspace as i32
        }
    };
    let completeness_impact = match d.completeness_impact {
        wb_core_engine::diagnostic::CompletenessStatus::Complete => {
            proto::CompletenessStatus::Complete as i32
        }
        wb_core_engine::diagnostic::CompletenessStatus::Partial => {
            proto::CompletenessStatus::Partial as i32
        }
        wb_core_engine::diagnostic::CompletenessStatus::Degraded => {
            proto::CompletenessStatus::Degraded as i32
        }
    };
    proto::DiagnosticItem {
        code: d.code.clone(),
        severity,
        message: d.message.clone(),
        target: d.target.as_ref().map(resource_identity_to_proto),
        supporting_evidence_ids: d
            .supporting_evidence_ids
            .iter()
            .map(|id| id.to_string())
            .collect(),
        scope: d.scope.clone().unwrap_or_default(),
        referenced_resource: d
            .referenced_resource
            .as_ref()
            .map(resource_identity_to_proto),
        unresolved_endpoint: d.unresolved_endpoint.clone().unwrap_or_default(),
        relevance,
        completeness_impact,
        first_observed_at: d.first_observed_at.clone().unwrap_or_default(),
        last_observed_at: d.last_observed_at.clone().unwrap_or_default(),
    }
}

/// Convert protobuf `DiagnosticItem` to domain `Diagnostic`.
pub fn proto_to_diagnostic(
    p: proto::DiagnosticItem,
) -> Result<wb_core_engine::diagnostic::Diagnostic, Status> {
    let severity = match proto::DiagnosticSeverity::try_from(p.severity) {
        Ok(proto::DiagnosticSeverity::Info) => wb_core_engine::diagnostic::DiagnosticSeverity::Info,
        Ok(proto::DiagnosticSeverity::Warning) => {
            wb_core_engine::diagnostic::DiagnosticSeverity::Warning
        }
        Ok(proto::DiagnosticSeverity::Error) => {
            wb_core_engine::diagnostic::DiagnosticSeverity::Error
        }
        _ => wb_core_engine::diagnostic::DiagnosticSeverity::Warning,
    };
    let relevance = match proto::DiagnosticRelevance::try_from(p.relevance) {
        Ok(proto::DiagnosticRelevance::Target) => {
            wb_core_engine::diagnostic::DiagnosticRelevance::Target
        }
        Ok(proto::DiagnosticRelevance::BlastRadius) => {
            wb_core_engine::diagnostic::DiagnosticRelevance::BlastRadius
        }
        Ok(proto::DiagnosticRelevance::Workspace) => {
            wb_core_engine::diagnostic::DiagnosticRelevance::Workspace
        }
        _ => wb_core_engine::diagnostic::DiagnosticRelevance::Workspace,
    };
    let completeness_impact = match proto::CompletenessStatus::try_from(p.completeness_impact) {
        Ok(proto::CompletenessStatus::Complete) => {
            wb_core_engine::diagnostic::CompletenessStatus::Complete
        }
        Ok(proto::CompletenessStatus::Partial) => {
            wb_core_engine::diagnostic::CompletenessStatus::Partial
        }
        Ok(proto::CompletenessStatus::Degraded) => {
            wb_core_engine::diagnostic::CompletenessStatus::Degraded
        }
        _ => wb_core_engine::diagnostic::CompletenessStatus::Partial,
    };

    let target = p.target.map(proto_to_resource_identity).transpose()?;
    let referenced_resource = p
        .referenced_resource
        .map(proto_to_resource_identity)
        .transpose()?;

    let mut supporting_evidence_ids = Vec::with_capacity(p.supporting_evidence_ids.len());
    for s in p.supporting_evidence_ids {
        if let Ok(id) = serde_json::from_str(&format!("\"{}\"", s)) {
            supporting_evidence_ids.push(id);
        }
    }

    let unresolved_endpoint = if p.unresolved_endpoint.is_empty() {
        None
    } else {
        Some(p.unresolved_endpoint)
    };
    let scope = if p.scope.is_empty() {
        None
    } else {
        Some(p.scope)
    };
    let first_observed_at = if p.first_observed_at.is_empty() {
        None
    } else {
        Some(p.first_observed_at)
    };
    let last_observed_at = if p.last_observed_at.is_empty() {
        None
    } else {
        Some(p.last_observed_at)
    };

    Ok(wb_core_engine::diagnostic::Diagnostic::new(
        p.code,
        severity,
        p.message,
        target,
        referenced_resource,
        unresolved_endpoint,
        scope,
        supporting_evidence_ids,
        relevance,
        completeness_impact,
        first_observed_at,
        last_observed_at,
    ))
}

/// Convert domain `ImpactAnswer` to protobuf `AnalyzeImpactResponse`.
pub fn impact_answer_to_proto(ans: ImpactAnswer) -> proto::AnalyzeImpactResponse {
    let completeness = Some(completeness_to_proto(&ans.completeness));
    let diagnostics = ans.diagnostics.iter().map(diagnostic_to_proto).collect();
    proto::AnalyzeImpactResponse {
        target: Some(resource_identity_to_proto(&ans.target)),
        summary: Some(impact_summary_to_proto(&ans.summary)),
        impacted_resources: ans
            .impacted_resources
            .iter()
            .map(impacted_resource_to_proto)
            .collect(),
        relationships: ans
            .relationships
            .iter()
            .map(answer_relationship_to_proto)
            .collect(),
        paths: ans.paths.iter().map(impact_path_to_proto).collect(),
        evidence: ans.evidence.iter().map(answer_evidence_to_proto).collect(),
        explanation_facts: ans
            .explanation_facts
            .iter()
            .map(explanation_fact_to_proto)
            .collect(),
        change_assessment: ans
            .change_assessment
            .as_ref()
            .map(change_assessment_to_proto),
        completeness,
        diagnostics,
        intelligence: None,
    }
}

// ---------------------------------------------------------------------------
// Analysis Intelligence Conversions
// ---------------------------------------------------------------------------

/// Convert domain `OutputStatus` to protobuf `OutputStatus` enum i32.
pub fn output_status_to_proto(status: OutputStatus) -> i32 {
    match status {
        OutputStatus::Complete => proto::OutputStatus::Complete as i32,
        OutputStatus::Partial => proto::OutputStatus::Partial as i32,
        OutputStatus::Degraded => proto::OutputStatus::Degraded as i32,
    }
}

/// Convert domain `RiskLevel` to protobuf `RiskLevel` enum i32.
pub fn risk_level_to_proto(level: RiskLevel) -> i32 {
    match level {
        RiskLevel::Low => proto::RiskLevel::Low as i32,
        RiskLevel::Medium => proto::RiskLevel::Medium as i32,
        RiskLevel::High => proto::RiskLevel::High as i32,
        RiskLevel::Critical => proto::RiskLevel::Critical as i32,
    }
}

/// Convert domain `ConfidenceLevel` to protobuf `ConfidenceLevel` enum i32.
pub fn confidence_level_to_proto(level: ConfidenceLevel) -> i32 {
    match level {
        ConfidenceLevel::Low => proto::ConfidenceLevel::Low as i32,
        ConfidenceLevel::Medium => proto::ConfidenceLevel::Medium as i32,
        ConfidenceLevel::High => proto::ConfidenceLevel::High as i32,
    }
}

/// Convert domain `ReasonCategory` to protobuf `ReasonCategory` enum i32.
pub fn reason_category_to_proto(cat: ReasonCategory) -> i32 {
    match cat {
        ReasonCategory::Exposure => proto::ReasonCategory::Exposure as i32,
        ReasonCategory::Propagation => proto::ReasonCategory::Propagation as i32,
        ReasonCategory::Relationship => proto::ReasonCategory::Relationship as i32,
        ReasonCategory::Evidence => proto::ReasonCategory::Evidence as i32,
        ReasonCategory::Uncertainty => proto::ReasonCategory::Uncertainty as i32,
        ReasonCategory::Limitation => proto::ReasonCategory::Limitation as i32,
    }
}

/// Convert domain `RecommendationPriority` to protobuf `RecommendationPriority` enum i32.
pub fn recommendation_priority_to_proto(priority: RecommendationPriority) -> i32 {
    match priority {
        RecommendationPriority::Low => proto::RecommendationPriority::Low as i32,
        RecommendationPriority::Medium => proto::RecommendationPriority::Medium as i32,
        RecommendationPriority::High => proto::RecommendationPriority::High as i32,
        RecommendationPriority::Critical => proto::RecommendationPriority::Critical as i32,
    }
}

/// Convert domain `RecommendationCategory` to protobuf `RecommendationCategory` enum i32.
pub fn recommendation_category_to_proto(cat: RecommendationCategory) -> i32 {
    match cat {
        RecommendationCategory::Validation => proto::RecommendationCategory::Validation as i32,
        RecommendationCategory::Monitoring => proto::RecommendationCategory::Monitoring as i32,
        RecommendationCategory::Isolation => proto::RecommendationCategory::Isolation as i32,
        RecommendationCategory::Rollback => proto::RecommendationCategory::Rollback as i32,
        RecommendationCategory::DependencyReview => {
            proto::RecommendationCategory::DependencyReview as i32
        }
        RecommendationCategory::Testing => proto::RecommendationCategory::Testing as i32,
        RecommendationCategory::Investigation => {
            proto::RecommendationCategory::Investigation as i32
        }
    }
}

/// Convert domain `AnalysisMetadata` to protobuf `AnalysisMetadata`.
pub fn analysis_metadata_to_proto(m: &AnalysisMetadata) -> proto::AnalysisMetadata {
    proto::AnalysisMetadata {
        engine_name: m.engine_name.clone(),
        engine_version: m.engine_version.clone(),
        schema_version: m.schema_version.clone(),
    }
}

/// Convert domain `OutputSummary` to protobuf `OutputSummary`.
pub fn output_summary_to_proto(s: &OutputSummary) -> proto::OutputSummary {
    proto::OutputSummary {
        target: Some(resource_identity_to_proto(&s.target)),
        status: output_status_to_proto(s.status),
        impacted_count: s.impacted_count as u32,
        direct_count: s.direct_count as u32,
        indirect_count: s.indirect_count as u32,
        max_depth: s.max_depth as u32,
        risk_level: risk_level_to_proto(s.risk_level),
        risk_score: u32::from(s.risk_score),
        confidence_level: confidence_level_to_proto(s.confidence_level),
        confidence_score: u32::from(s.confidence_score),
        recommendation_count: s.recommendation_count as u32,
        warning_count: s.warning_count as u32,
    }
}

/// Convert domain `AssemblyWarning` to protobuf `AssemblyWarning`.
pub fn assembly_warning_to_proto(w: &AssemblyWarning) -> proto::AssemblyWarning {
    proto::AssemblyWarning {
        code: w.code.clone(),
        message: w.message.clone(),
    }
}

/// Convert domain `RiskFactor` to protobuf `RiskFactor`.
pub fn risk_factor_to_proto(f: &RiskFactor) -> proto::RiskFactor {
    proto::RiskFactor {
        rule_id: f.rule_id.clone(),
        points: u32::from(f.points),
        description: f.description.clone(),
    }
}

/// Convert domain `ComponentRisk` to protobuf `ComponentRisk`.
pub fn component_risk_to_proto(c: &ComponentRisk) -> proto::ComponentRisk {
    proto::ComponentRisk {
        resource: Some(resource_identity_to_proto(&c.resource)),
        depth: c.depth as u32,
        impact_type: c.impact_type.clone(),
        score: u32::from(c.score),
        level: risk_level_to_proto(c.level),
        factors: c.factors.iter().map(risk_factor_to_proto).collect(),
    }
}

/// Convert domain `BlastRadiusRisk` to protobuf `BlastRadiusRisk`.
pub fn blast_radius_risk_to_proto(r: &BlastRadiusRisk) -> proto::BlastRadiusRisk {
    proto::BlastRadiusRisk {
        target: Some(resource_identity_to_proto(&r.target)),
        score: u32::from(r.score),
        level: risk_level_to_proto(r.level),
        summary_factors: r.summary_factors.iter().map(risk_factor_to_proto).collect(),
        components: r.components.iter().map(component_risk_to_proto).collect(),
    }
}

/// Convert domain `ConfidenceFactor` to protobuf `ConfidenceFactor`, preserving signed deltas.
pub fn confidence_factor_to_proto(f: &ConfidenceFactor) -> proto::ConfidenceFactor {
    proto::ConfidenceFactor {
        rule_id: f.rule_id.clone(),
        delta: i32::from(f.delta),
        description: f.description.clone(),
    }
}

/// Convert domain `AnalysisConfidence` to protobuf `AnalysisConfidence`.
pub fn analysis_confidence_to_proto(c: &AnalysisConfidence) -> proto::AnalysisConfidence {
    proto::AnalysisConfidence {
        target: Some(resource_identity_to_proto(&c.target)),
        score: u32::from(c.score),
        level: confidence_level_to_proto(c.level),
        summary: c.summary.clone(),
        factors: c.factors.iter().map(confidence_factor_to_proto).collect(),
    }
}

/// Convert domain `ExplanationReason` to protobuf `ExplanationReason`.
pub fn explanation_reason_to_proto(r: &ExplanationReason) -> proto::ExplanationReason {
    proto::ExplanationReason {
        rule_id: r.rule_id.clone(),
        category: reason_category_to_proto(r.category),
        text: r.text.clone(),
    }
}

/// Convert domain `EvidenceReference` to protobuf `EvidenceReference`.
pub fn evidence_reference_to_proto(e: &EvidenceReference) -> proto::EvidenceReference {
    proto::EvidenceReference {
        id: e.id.to_string(),
        resolved: e.resolved,
        provider: e.provider.clone(),
        collector: e.collector.clone(),
        observation_type: e.observation_type.clone(),
        observed_at: e.observed_at.clone(),
    }
}

/// Convert domain `RelationshipExplanation` to protobuf `RelationshipExplanation`.
pub fn relationship_explanation_to_proto(
    r: &RelationshipExplanation,
) -> proto::RelationshipExplanation {
    proto::RelationshipExplanation {
        source: Some(resource_identity_to_proto(&r.source)),
        target: Some(resource_identity_to_proto(&r.target)),
        kind: r.kind.clone(),
        category: r.category.clone(),
        state: r.state.clone(),
        description: r.description.clone(),
        evidence_ids: r.evidence_ids.iter().map(|id| id.to_string()).collect(),
    }
}

/// Convert domain `PropagationExplanation` to protobuf `PropagationExplanation`.
pub fn propagation_explanation_to_proto(
    p: &PropagationExplanation,
) -> proto::PropagationExplanation {
    proto::PropagationExplanation {
        depth: p.depth as u32,
        chain: p.chain.iter().map(resource_identity_to_proto).collect(),
        relationships: p
            .relationships
            .iter()
            .map(relationship_explanation_to_proto)
            .collect(),
        evidence_references: p
            .evidence_references
            .iter()
            .map(evidence_reference_to_proto)
            .collect(),
        summary: p.summary.clone(),
    }
}

/// Convert domain `ComponentExplanation` to protobuf `ComponentExplanation`.
pub fn component_explanation_to_proto(c: &ComponentExplanation) -> proto::ComponentExplanation {
    proto::ComponentExplanation {
        resource: Some(resource_identity_to_proto(&c.resource)),
        impact_type: c.impact_type.clone(),
        depth: c.depth as u32,
        summary: c.summary.clone(),
        reasons: c.reasons.iter().map(explanation_reason_to_proto).collect(),
        paths: c
            .paths
            .iter()
            .map(propagation_explanation_to_proto)
            .collect(),
        relationships: c
            .relationships
            .iter()
            .map(relationship_explanation_to_proto)
            .collect(),
        evidence_references: c
            .evidence_references
            .iter()
            .map(evidence_reference_to_proto)
            .collect(),
    }
}

/// Convert domain `UncertaintyItem` to protobuf `UncertaintyItem`.
pub fn uncertainty_item_to_proto(u: &UncertaintyItem) -> proto::UncertaintyItem {
    proto::UncertaintyItem {
        rule_id: u.rule_id.clone(),
        source: u.source.clone(),
        message: u.message.clone(),
    }
}

/// Convert domain `ImpactExplanation` to protobuf `ImpactExplanation`.
pub fn impact_explanation_to_proto(e: &ImpactExplanation) -> proto::ImpactExplanation {
    proto::ImpactExplanation {
        target: Some(resource_identity_to_proto(&e.target)),
        change_type: e.change_type.clone(),
        overall_summary: e.overall_summary.clone(),
        components: e
            .components
            .iter()
            .map(component_explanation_to_proto)
            .collect(),
        propagations: e
            .propagations
            .iter()
            .map(propagation_explanation_to_proto)
            .collect(),
        supporting_evidence: e
            .supporting_evidence
            .iter()
            .map(evidence_reference_to_proto)
            .collect(),
        uncertainties_and_limitations: e
            .uncertainties_and_limitations
            .iter()
            .map(uncertainty_item_to_proto)
            .collect(),
    }
}

/// Convert domain `RecommendationTrigger` to protobuf `RecommendationTrigger`.
pub fn recommendation_trigger_to_proto(t: &RecommendationTrigger) -> proto::RecommendationTrigger {
    proto::RecommendationTrigger {
        source: t.source.clone(),
        fact: t.fact.clone(),
    }
}

/// Convert domain `RecommendationEvidence` to protobuf `RecommendationEvidence`.
pub fn recommendation_evidence_to_proto(
    e: &RecommendationEvidence,
) -> proto::RecommendationEvidence {
    proto::RecommendationEvidence {
        evidence_ids: e.evidence_ids.iter().map(|id| id.to_string()).collect(),
        rule_references: e.rule_references.clone(),
    }
}

/// Convert domain `EngineeringRecommendation` to protobuf `EngineeringRecommendation`.
pub fn engineering_recommendation_to_proto(
    r: &EngineeringRecommendation,
) -> proto::EngineeringRecommendation {
    proto::EngineeringRecommendation {
        rule_id: r.rule_id.clone(),
        category: recommendation_category_to_proto(r.category),
        priority: recommendation_priority_to_proto(r.priority),
        title: r.title.clone(),
        action: r.action.clone(),
        triggers: r
            .triggers
            .iter()
            .map(recommendation_trigger_to_proto)
            .collect(),
        affected_components: r
            .affected_components
            .iter()
            .map(resource_identity_to_proto)
            .collect(),
        references: Some(recommendation_evidence_to_proto(&r.references)),
        uncertainty_note: r.uncertainty_note.clone(),
    }
}

/// Convert domain `RecommendationSet` to protobuf `RecommendationSet`.
pub fn recommendation_set_to_proto(rs: &RecommendationSet) -> proto::RecommendationSet {
    proto::RecommendationSet {
        target: Some(resource_identity_to_proto(&rs.target)),
        summary: rs.summary.clone(),
        recommendations: rs
            .recommendations
            .iter()
            .map(engineering_recommendation_to_proto)
            .collect(),
    }
}

/// Convert the intelligence layer of an `AnalysisOutput` into protobuf `AnalysisIntelligence`.
pub fn analysis_intelligence_to_proto(output: &AnalysisOutput) -> proto::AnalysisIntelligence {
    proto::AnalysisIntelligence {
        metadata: Some(analysis_metadata_to_proto(&output.metadata)),
        status: output_status_to_proto(output.status),
        summary: Some(output_summary_to_proto(&output.summary)),
        risk: Some(blast_radius_risk_to_proto(&output.risk)),
        confidence: Some(analysis_confidence_to_proto(&output.confidence)),
        explanation: Some(impact_explanation_to_proto(&output.explanation)),
        recommendations: Some(recommendation_set_to_proto(&output.recommendations)),
        warnings: output
            .warnings
            .iter()
            .map(assembly_warning_to_proto)
            .collect(),
    }
}

/// Convert a complete `AnalysisOutput` into protobuf `AnalyzeImpactResponse` (preserving
/// all existing `ImpactAnswer` fields and attaching `intelligence`).
pub fn analysis_output_to_proto(output: AnalysisOutput) -> proto::AnalyzeImpactResponse {
    let intelligence = analysis_intelligence_to_proto(&output);
    let mut resp = impact_answer_to_proto(output.answer);
    resp.intelligence = Some(intelligence);
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use wb_core_engine::answer::{
        AnswerEvidence, AnswerRelationship, ExplanationFact, ImpactAnswer, ImpactPath,
        ImpactSummary,
    };
    use wb_core_engine::diagnostic::{
        diagnostic_code, AnalysisCompleteness, Diagnostic, DiagnosticRelevance, DiagnosticSeverity,
    };
    use wb_core_engine::history::RelationshipState;
    use wb_core_engine::impact::{ChangeAssessment, ChangeType, ImpactedResource};
    use wb_core_engine::output::OutputAssembler;
    use wb_core_engine::relationship::RelationshipKind;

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
        impact: wb_core_engine::diagnostic::CompletenessStatus,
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

    // 1. Proto conversion of a complete output
    #[test]
    fn test_proto_conversion_complete_output() {
        let target = res("user-db");
        let ev_id = EvidenceId::new();
        let ev = make_evidence(ev_id);
        let rel = make_rel(
            "user-svc",
            "user-db",
            RelationshipState::Supported,
            vec![ev_id],
        );
        let path = ImpactPath::new(
            vec![res("user-db"), res("user-svc")],
            vec![rel.relationship.clone()],
        );

        let impacted = vec![ImpactedResource::new(res("user-svc"), 1)];
        let mut answer = base_answer(
            target.clone(),
            impacted,
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );
        answer.evidence.push(ev);
        answer.relationships.push(rel.clone());
        answer.paths.push(path.clone());
        answer
            .explanation_facts
            .push(ExplanationFact::new(path, vec![rel], vec![ev_id]));

        let output = OutputAssembler::assemble(&answer);
        let proto_resp = analysis_output_to_proto(output.clone());

        assert!(proto_resp.target.is_some());
        let intel = proto_resp
            .intelligence
            .expect("intelligence must be present");
        assert_eq!(intel.status, proto::OutputStatus::Complete as i32);
        let meta = intel.metadata.expect("metadata must be present");
        assert_eq!(meta.engine_name, "WhatBreaks Core Engine");
        assert_eq!(meta.schema_version, "1.0.0");
        let summary = intel.summary.expect("summary must be present");
        assert_eq!(summary.impacted_count, 1);
        assert_eq!(summary.direct_count, 1);
        assert_eq!(summary.indirect_count, 0);
        assert_eq!(summary.warning_count, 0);
    }

    // 2. Risk score and level preservation
    #[test]
    fn test_proto_preserves_risk_score_and_level() {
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
        let expected_score = u32::from(output.risk.score);
        let expected_level = risk_level_to_proto(output.risk.level);

        let proto_resp = analysis_output_to_proto(output);
        let risk = proto_resp.intelligence.unwrap().risk.unwrap();
        assert_eq!(risk.score, expected_score);
        assert_eq!(risk.level, expected_level);
        assert_eq!(risk.components.len(), 5);
        assert!(!risk.summary_factors.is_empty());
    }

    // 3. Confidence score, level, and signed factors
    #[test]
    fn test_proto_preserves_confidence_and_signed_factors() {
        let target = res("unmonitored-svc");
        let impacted = vec![ImpactedResource::new(res("consumer-1"), 1)];
        let diag = make_diag(
            diagnostic_code::UNRESOLVED_REFERENCE,
            DiagnosticSeverity::Error,
            DiagnosticRelevance::BlastRadius,
            wb_core_engine::diagnostic::CompletenessStatus::Degraded,
            target.clone(),
        );
        let mut answer = base_answer(
            target,
            impacted,
            Some(ChangeType::Scale),
            AnalysisCompleteness::degraded(vec!["Collector offline".into()]),
        );
        answer.diagnostics.push(diag);

        let output = OutputAssembler::assemble(&answer);
        let expected_score = u32::from(output.confidence.score);
        let has_negative_delta = output.confidence.factors.iter().any(|f| f.delta < 0);
        assert!(has_negative_delta, "Expected negative delta factor");

        let proto_resp = analysis_output_to_proto(output);
        let conf = proto_resp.intelligence.unwrap().confidence.unwrap();
        assert_eq!(conf.score, expected_score);
        assert_eq!(conf.level, proto::ConfidenceLevel::Low as i32);
        assert!(
            conf.factors.iter().any(|f| f.delta < 0),
            "Signed negative confidence delta must be preserved in proto"
        );
    }

    // 4. Explanation propagation chains
    #[test]
    fn test_proto_preserves_explanation_propagation_chains() {
        let target = res("core-db");
        let ev1 = make_evidence(EvidenceId::new());
        let ev2 = make_evidence(EvidenceId::new());
        let rel1 = make_rel(
            "order-svc",
            "core-db",
            RelationshipState::Supported,
            vec![ev1.id],
        );
        let rel2 = make_rel(
            "gateway",
            "order-svc",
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
            target,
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
        let proto_resp = analysis_output_to_proto(output);
        let exp = proto_resp.intelligence.unwrap().explanation.unwrap();
        assert_eq!(exp.propagations.len(), 2);
        assert_eq!(exp.propagations[0].chain.len(), 2);
        assert_eq!(exp.propagations[1].chain.len(), 3);
        assert_eq!(exp.components.len(), 2);
    }

    // 5. Recommendation priorities and references
    #[test]
    fn test_proto_preserves_recommendation_priorities_and_references() {
        let target = res("auth-core");
        let impacted = vec![ImpactedResource::new(res("svc-1"), 1)];
        let answer = base_answer(
            target,
            impacted,
            Some(ChangeType::Delete),
            AnalysisCompleteness::complete(),
        );

        let output = OutputAssembler::assemble(&answer);
        let proto_resp = analysis_output_to_proto(output);
        let rec_set = proto_resp.intelligence.unwrap().recommendations.unwrap();
        assert!(!rec_set.recommendations.is_empty());
        for rec in &rec_set.recommendations {
            assert_ne!(
                rec.priority,
                proto::RecommendationPriority::Unspecified as i32
            );
            assert_ne!(
                rec.category,
                proto::RecommendationCategory::Unspecified as i32
            );
            assert!(rec.references.is_some());
        }
    }

    // 6. Evidence reference resolution and unresolved references
    #[test]
    fn test_proto_preserves_resolved_and_unresolved_evidence_refs() {
        let target = res("db");
        let resolved_id = EvidenceId::new();
        let unresolved_id = EvidenceId::new();
        let ev = make_evidence(resolved_id);
        let rel = make_rel(
            "api",
            "db",
            RelationshipState::Supported,
            vec![resolved_id, unresolved_id],
        );
        let path = ImpactPath::new(vec![res("db"), res("api")], vec![rel.relationship.clone()]);

        let impacted = vec![ImpactedResource::new(res("api"), 1)];
        let mut answer = base_answer(
            target,
            impacted,
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );
        answer.evidence.push(ev);
        answer.relationships.push(rel.clone());
        answer.paths.push(path.clone());
        answer.explanation_facts.push(ExplanationFact::new(
            path,
            vec![rel],
            vec![resolved_id, unresolved_id],
        ));

        let output = OutputAssembler::assemble(&answer);
        let proto_resp = analysis_output_to_proto(output);
        let exp = proto_resp.intelligence.unwrap().explanation.unwrap();

        let res_ref = exp
            .supporting_evidence
            .iter()
            .find(|e| e.id == resolved_id.to_string())
            .expect("resolved evidence must be present");
        assert!(res_ref.resolved);
        assert!(res_ref.provider.is_some());
        assert!(res_ref.collector.is_some());

        let unres_ref = exp
            .supporting_evidence
            .iter()
            .find(|e| e.id == unresolved_id.to_string())
            .expect("unresolved evidence must be present");
        assert!(!unres_ref.resolved);
        assert!(unres_ref.provider.is_none());
    }

    // 7. Partial completeness
    #[test]
    fn test_proto_partial_completeness() {
        let target = res("cache-svc");
        let answer = base_answer(
            target,
            Vec::new(),
            Some(ChangeType::Scale),
            AnalysisCompleteness::partial(vec!["Scope incomplete".into()]),
        );

        let output = OutputAssembler::assemble(&answer);
        let proto_resp = analysis_output_to_proto(output);
        let intel = proto_resp.intelligence.unwrap();
        assert_eq!(intel.status, proto::OutputStatus::Partial as i32);
        assert_eq!(
            intel.summary.unwrap().status,
            proto::OutputStatus::Partial as i32
        );
    }

    // 8. Degraded completeness
    #[test]
    fn test_proto_degraded_completeness() {
        let target = res("storage-svc");
        let answer = base_answer(
            target,
            Vec::new(),
            Some(ChangeType::Delete),
            AnalysisCompleteness::degraded(vec!["Unobserved target".into()]),
        );

        let output = OutputAssembler::assemble(&answer);
        let proto_resp = analysis_output_to_proto(output);
        let intel = proto_resp.intelligence.unwrap();
        assert_eq!(intel.status, proto::OutputStatus::Degraded as i32);
        assert_eq!(
            intel.summary.unwrap().status,
            proto::OutputStatus::Degraded as i32
        );
    }

    // 9. Assembly warnings
    #[test]
    fn test_proto_preserves_assembly_warnings() {
        let target = res("svc-a");
        let answer = base_answer(
            target,
            Vec::new(),
            Some(ChangeType::Scale),
            AnalysisCompleteness::complete(),
        );
        let mut output = OutputAssembler::assemble(&answer);
        output.warnings.push(AssemblyWarning::new(
            "WARN-TEST",
            "Simulated assembly warning",
        ));
        output.summary.warning_count = output.warnings.len();

        let proto_resp = analysis_output_to_proto(output);
        let intel = proto_resp.intelligence.unwrap();
        assert_eq!(intel.warnings.len(), 1);
        assert_eq!(intel.warnings[0].code, "WARN-TEST");
        assert_eq!(intel.warnings[0].message, "Simulated assembly warning");
        assert_eq!(intel.summary.unwrap().warning_count, 1);
    }

    // 10. Empty recommendations
    #[test]
    fn test_proto_handles_empty_recommendations() {
        let target = res("svc-b");
        let answer = base_answer(
            target,
            Vec::new(),
            Some(ChangeType::Scale),
            AnalysisCompleteness::complete(),
        );
        let mut output = OutputAssembler::assemble(&answer);
        output.recommendations.recommendations.clear();
        output.summary.recommendation_count = 0;

        let proto_resp = analysis_output_to_proto(output);
        let intel = proto_resp.intelligence.unwrap();
        assert!(intel.recommendations.unwrap().recommendations.is_empty());
        assert_eq!(intel.summary.unwrap().recommendation_count, 0);
    }

    // 11. Deterministic conversion
    #[test]
    fn test_proto_deterministic_conversion() {
        let target = res("billing-db");
        let ev_id = EvidenceId::new();
        let ev = make_evidence(ev_id);
        let rel = make_rel(
            "billing-svc",
            "billing-db",
            RelationshipState::Supported,
            vec![ev_id],
        );
        let path = ImpactPath::new(
            vec![res("billing-db"), res("billing-svc")],
            vec![rel.relationship.clone()],
        );
        let impacted = vec![ImpactedResource::new(res("billing-svc"), 1)];
        let mut answer = base_answer(
            target,
            impacted,
            Some(ChangeType::Replace),
            AnalysisCompleteness::complete(),
        );
        answer.evidence.push(ev);
        answer.relationships.push(rel.clone());
        answer.paths.push(path.clone());
        answer
            .explanation_facts
            .push(ExplanationFact::new(path, vec![rel], vec![ev_id]));

        let out1 = OutputAssembler::assemble(&answer);
        let out2 = OutputAssembler::assemble(&answer);
        let p1 = analysis_output_to_proto(out1);
        let p2 = analysis_output_to_proto(out2);
        assert_eq!(p1, p2);
    }

    // 12. Existing impact response compatibility
    #[test]
    fn test_existing_impact_answer_to_proto_compatibility() {
        let target = res("svc-legacy");
        let answer = base_answer(
            target.clone(),
            vec![ImpactedResource::new(res("caller"), 1)],
            Some(ChangeType::Update),
            AnalysisCompleteness::complete(),
        );

        let legacy_proto = impact_answer_to_proto(answer.clone());
        assert!(legacy_proto.intelligence.is_none());

        let assembled_proto = analysis_output_to_proto(OutputAssembler::assemble(&answer));
        assert!(assembled_proto.intelligence.is_some());
        assert_eq!(assembled_proto.target, legacy_proto.target);
        assert_eq!(assembled_proto.summary, legacy_proto.summary);
        assert_eq!(
            assembled_proto.impacted_resources,
            legacy_proto.impacted_resources
        );
        assert_eq!(assembled_proto.completeness, legacy_proto.completeness);
    }
}

package answer

// ResourceIdentity uniquely identifies an infrastructure resource across providers.
type ResourceIdentity struct {
	Provider     string `json:"provider"`
	ResourceType string `json:"resource_type"`
	ProviderID   string `json:"provider_id"`
}

// EvidenceSource identifies the origin of an evidence observation.
type EvidenceSource struct {
	Provider  string `json:"provider"`
	Collector string `json:"collector"`
}

// Relationship models a directed semantic link between two infrastructure resources.
type Relationship struct {
	Source   ResourceIdentity `json:"source"`
	Target   ResourceIdentity `json:"target"`
	Kind     string           `json:"kind"`
	Category string           `json:"category"`
}

// ChangeType identifies the nature of a proposed change.
type ChangeType string

const (
	ChangeTypeDelete  ChangeType = "DELETE"
	ChangeTypeUpdate  ChangeType = "UPDATE"
	ChangeTypeScale   ChangeType = "SCALE"
	ChangeTypeReplace ChangeType = "REPLACE"
)

// ProposedChange defines the change intent specified by the caller.
type ProposedChange struct {
	ChangeType ChangeType `json:"change_type"`
	Details    string     `json:"details,omitempty"`
}

// ChangeAssessment provides the deterministic assessment of the proposed change.
type ChangeAssessment struct {
	ChangeType   ChangeType `json:"change_type"`
	ImpactNature string     `json:"impact_nature"`
	Assumptions  []string   `json:"assumptions"`
	Limitations  []string   `json:"limitations"`
}

// ImpactSummary provides deterministic aggregate facts summarizing the candidate blast radius.
type ImpactSummary struct {
	ImpactedCount uint32 `json:"impacted_count"`
	DirectCount   uint32 `json:"direct_count"`
	IndirectCount uint32 `json:"indirect_count"`
	MaxDepth      uint32 `json:"max_depth"`
}

// ImpactedResource pairs an impacted resource identity with its shortest hop distance.
type ImpactedResource struct {
	Resource     ResourceIdentity `json:"resource"`
	Depth        uint32           `json:"depth"`
	ImpactType   string           `json:"impact_type,omitempty"`
	ImpactReason string           `json:"impact_reason,omitempty"`
}

// AnswerRelationship represents an infrastructure relationship with its derived operational state and supporting evidence IDs.
type AnswerRelationship struct {
	Relationship Relationship `json:"relationship"`
	State        string       `json:"state"`
	EvidenceIDs  []string     `json:"evidence_ids"`
}

// ImpactPath represents a directed traversal path of resources and relationships.
type ImpactPath struct {
	Resources     []ResourceIdentity `json:"resources"`
	Relationships []Relationship     `json:"relationships"`
}

// AnswerEvidence represents lightweight factual metadata supporting relationships in the answer.
type AnswerEvidence struct {
	ID              string         `json:"id"`
	Source          EvidenceSource `json:"source"`
	ObservedAt      string         `json:"observed_at"`
	ObservationType string         `json:"observation_type"`
}

// ExplanationFact provides a structured, factual explanation of why a resource is candidate-impacted.
type ExplanationFact struct {
	Path          ImpactPath           `json:"path"`
	Relationships []AnswerRelationship `json:"relationships"`
	EvidenceIDs   []string             `json:"evidence_ids"`
}

// AnalysisCompleteness describes whether the impact analysis is complete, partial, or degraded.
type AnalysisCompleteness struct {
	IsComplete bool     `json:"is_complete"`
	Status     string   `json:"status"`
	Reasons    []string `json:"reasons,omitempty"`
}

// DiagnosticItem represents an operational or completeness diagnostic affecting an impact analysis.
type DiagnosticItem struct {
	Code               string            `json:"code"`
	Severity           string            `json:"severity"`
	Message            string            `json:"message"`
	Subject            *ResourceIdentity `json:"subject,omitempty"`
	ReferencedResource *ResourceIdentity `json:"referenced_resource,omitempty"`
	UnresolvedEndpoint string            `json:"unresolved_endpoint,omitempty"`
	Scope              string            `json:"scope,omitempty"`
	EvidenceIDs        []string          `json:"evidence_ids,omitempty"`
	Relevance          string            `json:"relevance,omitempty"`
	CompletenessImpact string            `json:"completeness_impact,omitempty"`
	FirstObservedAt    string            `json:"first_observed_at,omitempty"`
	LastObservedAt     string            `json:"last_observed_at,omitempty"`
}

// ImpactAnswer is the complete deterministic, explainable answer returned by the Answer Engine.
type ImpactAnswer struct {
	Target            ResourceIdentity      `json:"target"`
	Summary           ImpactSummary         `json:"summary"`
	ImpactedResources []ImpactedResource    `json:"impacted_resources"`
	Relationships     []AnswerRelationship  `json:"relationships"`
	Paths             []ImpactPath          `json:"paths"`
	Evidence          []AnswerEvidence      `json:"evidence"`
	ExplanationFacts  []ExplanationFact     `json:"explanation_facts"`
	ChangeAssessment  *ChangeAssessment     `json:"change_assessment,omitempty"`
	Completeness      *AnalysisCompleteness `json:"completeness,omitempty"`
	Diagnostics       []DiagnosticItem      `json:"diagnostics,omitempty"`
	Intelligence      *AnalysisIntelligence `json:"intelligence,omitempty"`
}

// ---------------------------------------------------------------------------
// Analysis Intelligence DTOs
// ---------------------------------------------------------------------------

// AnalysisMetadata carries static engine and schema version metadata.
type AnalysisMetadata struct {
	EngineName    string `json:"engine_name"`
	EngineVersion string `json:"engine_version"`
	SchemaVersion string `json:"schema_version"`
}

// OutputSummary provides top-level executive metrics across impact, risk, confidence, and recommendations.
type OutputSummary struct {
	Target              ResourceIdentity `json:"target"`
	Status              string           `json:"status"`
	ImpactedCount       uint32           `json:"impacted_count"`
	DirectCount         uint32           `json:"direct_count"`
	IndirectCount       uint32           `json:"indirect_count"`
	MaxDepth            uint32           `json:"max_depth"`
	RiskLevel           string           `json:"risk_level"`
	RiskScore           uint32           `json:"risk_score"`
	ConfidenceLevel     string           `json:"confidence_level"`
	ConfidenceScore     uint32           `json:"confidence_score"`
	RecommendationCount uint32           `json:"recommendation_count"`
	WarningCount        uint32           `json:"warning_count"`
}

// AssemblyWarning records a non-fatal consistency anomaly detected during output assembly.
type AssemblyWarning struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}

// RiskFactor describes a single rule-backed contribution to a risk score.
type RiskFactor struct {
	RuleID      string `json:"rule_id"`
	Points      uint32 `json:"points"`
	Description string `json:"description"`
}

// ComponentRisk represents the risk assessment for a single impacted component.
type ComponentRisk struct {
	Resource   ResourceIdentity `json:"resource"`
	Depth      uint32           `json:"depth"`
	ImpactType string           `json:"impact_type"`
	Score      uint32           `json:"score"`
	Level      string           `json:"level"`
	Factors    []RiskFactor     `json:"factors"`
}

// BlastRadiusRisk represents the aggregate risk assessment for the blast radius.
type BlastRadiusRisk struct {
	Target         ResourceIdentity `json:"target"`
	Score          uint32           `json:"score"`
	Level          string           `json:"level"`
	SummaryFactors []RiskFactor     `json:"summary_factors"`
	Components     []ComponentRisk  `json:"components"`
}

// ConfidenceFactor describes a signed rule-backed contribution or penalty to confidence.
type ConfidenceFactor struct {
	RuleID      string `json:"rule_id"`
	Delta       int32  `json:"delta"`
	Description string `json:"description"`
}

// AnalysisConfidence represents the evidential confidence assessment.
type AnalysisConfidence struct {
	Target  ResourceIdentity   `json:"target"`
	Score   uint32             `json:"score"`
	Level   string             `json:"level"`
	Summary string             `json:"summary"`
	Factors []ConfidenceFactor `json:"factors"`
}

// ExplanationReason provides a single rule-backed explanation reason.
type ExplanationReason struct {
	RuleID   string `json:"rule_id"`
	Category string `json:"category"`
	Text     string `json:"text"`
}

// EvidenceReference represents a resolved or unresolved reference to an evidence observation.
type EvidenceReference struct {
	ID              string  `json:"id"`
	Resolved        bool    `json:"resolved"`
	Provider        *string `json:"provider,omitempty"`
	Collector       *string `json:"collector,omitempty"`
	ObservationType *string `json:"observation_type,omitempty"`
	ObservedAt      *string `json:"observed_at,omitempty"`
}

// RelationshipExplanation describes a recorded relationship along an impact path.
type RelationshipExplanation struct {
	Source      ResourceIdentity `json:"source"`
	Target      ResourceIdentity `json:"target"`
	Kind        string           `json:"kind"`
	Category    string           `json:"category"`
	State       string           `json:"state"`
	Description string           `json:"description"`
	EvidenceIDs []string         `json:"evidence_ids"`
}

// PropagationExplanation explains a single propagation chain.
type PropagationExplanation struct {
	Depth              uint32                    `json:"depth"`
	Chain              []ResourceIdentity        `json:"chain"`
	Relationships      []RelationshipExplanation `json:"relationships"`
	EvidenceReferences []EvidenceReference       `json:"evidence_references"`
	Summary            string                    `json:"summary"`
}

// ComponentExplanation provides a structured explanation for a single impacted resource.
type ComponentExplanation struct {
	Resource           ResourceIdentity          `json:"resource"`
	ImpactType         string                    `json:"impact_type"`
	Depth              uint32                    `json:"depth"`
	Summary            string                    `json:"summary"`
	Reasons            []ExplanationReason       `json:"reasons"`
	Paths              []PropagationExplanation  `json:"paths"`
	Relationships      []RelationshipExplanation `json:"relationships"`
	EvidenceReferences []EvidenceReference       `json:"evidence_references"`
}

// UncertaintyItem captures a distinct uncertainty or limitation separate from confirmed facts.
type UncertaintyItem struct {
	RuleID  string `json:"rule_id"`
	Source  string `json:"source"`
	Message string `json:"message"`
}

// ImpactExplanation provides the complete structured explanation for an impact analysis.
type ImpactExplanation struct {
	Target                      ResourceIdentity         `json:"target"`
	ChangeType                  *string                  `json:"change_type,omitempty"`
	OverallSummary              string                   `json:"overall_summary"`
	Components                  []ComponentExplanation   `json:"components"`
	Propagations                []PropagationExplanation `json:"propagations"`
	SupportingEvidence          []EvidenceReference      `json:"supporting_evidence"`
	UncertaintiesAndLimitations []UncertaintyItem        `json:"uncertainties_and_limitations"`
}

// RecommendationTrigger describes a factual condition that triggered a recommendation.
type RecommendationTrigger struct {
	Source string `json:"source"`
	Fact   string `json:"fact"`
}

// RecommendationEvidence captures evidence and rule references grounding a recommendation.
type RecommendationEvidence struct {
	EvidenceIDs    []string `json:"evidence_ids"`
	RuleReferences []string `json:"rule_references"`
}

// EngineeringRecommendation represents a single actionable engineering recommendation.
type EngineeringRecommendation struct {
	RuleID             string                  `json:"rule_id"`
	Category           string                  `json:"category"`
	Priority           string                  `json:"priority"`
	Title              string                  `json:"title"`
	Action             string                  `json:"action"`
	Triggers           []RecommendationTrigger `json:"triggers"`
	AffectedComponents []ResourceIdentity      `json:"affected_components"`
	References         *RecommendationEvidence `json:"references,omitempty"`
	UncertaintyNote    *string                 `json:"uncertainty_note,omitempty"`
}

// RecommendationSet contains all deterministically ordered engineering recommendations.
type RecommendationSet struct {
	Target          ResourceIdentity            `json:"target"`
	Summary         string                      `json:"summary"`
	Recommendations []EngineeringRecommendation `json:"recommendations"`
}

// AnalysisIntelligence encapsulates the assembled deterministic risk, confidence,
// explanation, recommendation, and warning outputs from the Rust Core Engine.
type AnalysisIntelligence struct {
	Metadata        *AnalysisMetadata   `json:"metadata,omitempty"`
	Status          string              `json:"status"`
	Summary         *OutputSummary      `json:"summary,omitempty"`
	Risk            *BlastRadiusRisk    `json:"risk,omitempty"`
	Confidence      *AnalysisConfidence `json:"confidence,omitempty"`
	Explanation     *ImpactExplanation  `json:"explanation,omitempty"`
	Recommendations *RecommendationSet  `json:"recommendations,omitempty"`
	Warnings        []AssemblyWarning   `json:"warnings"`
}

// ImpactRequest defines the incoming payload for impact analysis.
type ImpactRequest struct {
	Target         *ResourceIdentity `json:"target"`
	Direction      string            `json:"direction"`
	MaxDepth       uint32            `json:"max_depth"`
	WorkspaceID    string            `json:"workspace_id,omitempty"`
	ProposedChange *ProposedChange   `json:"proposed_change,omitempty"`
}

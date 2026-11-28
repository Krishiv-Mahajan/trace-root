export interface ResourceIdentity {
  provider: string;
  resource_type: string;
  provider_id: string;
}

export interface ResourceItem {
  provider: string;
  resource_type: string;
  provider_id: string;
  first_observed_at: string;
  last_observed_at: string;
}

export interface ListResourcesResponse {
  workspace_id: string;
  total: number;
  resources: ResourceItem[];
  clusters?: string[];
}

export interface ResourceRelationshipItem {
  source: ResourceIdentity;
  target: ResourceIdentity;
  kind: string;
  category: string;
  direction: "OUTGOING" | "INCOMING";
  peer: ResourceIdentity;
  evidence_ids?: string[];
  first_observed_at: string;
  last_observed_at: string;
}

export interface DependencyRelationship {
  source: ResourceIdentity;
  target: ResourceIdentity;
  kind: string;
  category: string;
  first_observed_at: string;
  last_observed_at: string;
}

export interface ListDependenciesResponse {
  workspace_id: string;
  total: number;
  relationships: DependencyRelationship[];
}

export interface ComponentHealth {
  status: "healthy" | "degraded" | "unavailable" | "not_configured" | string;
  message?: string;
  details?: Record<string, any>;
}

export interface ClusterDetail {
  name: string;
  active: boolean;
  connected: boolean;
  status: "not_configured" | "unreachable" | "pending_sync" | "connected_empty" | "connected_with_resources" | string;
  resource_count: number;
  has_synced: boolean;
  last_synced_at?: string;
  error?: string;
}

export interface ListClustersResponse {
  workspace_id: string;
  active_cluster?: string;
  configured: boolean;
  connected: boolean;
  status: string;
  error?: string;
  clusters: ClusterDetail[];
}

export interface SystemHealthResponse {
  status: "healthy" | "degraded" | "unavailable" | string;
  timestamp: string;
  uptime: number;
  environment: string;
  components: Record<string, ComponentHealth>;
}

export interface ResourceDetailResponse {
  workspace_id: string;
  resource: ResourceItem;
  relationships: ResourceRelationshipItem[];
}

export interface DiscoverySyncResponse {
  workspace_id: string;
  status: "COMPLETED" | "PARTIAL";
  evidence_count: number;
  resources_created: number;
  resources_updated: number;
  resources_total: number;
  relationships_created: number;
  relationships_total: number;
  conflicts_count: number;
  duration_ms: number;
}

export type ChangeType = "DELETE" | "UPDATE" | "SCALE" | "REPLACE";

export interface ProposedChange {
  change_type: ChangeType;
  details?: string;
}

export interface ImpactRequest {
  target: ResourceIdentity;
  direction: "incoming" | "outgoing";
  max_depth: number;
  workspace_id?: string;
  proposed_change?: ProposedChange;
}

export interface ImpactSummary {
  impacted_count: number;
  direct_count: number;
  indirect_count: number;
  max_depth: number;
}

export interface ImpactedResource {
  resource: ResourceIdentity;
  depth: number;
  impact_type?: string;
  impact_reason?: string;
}

export interface AnswerRelationship {
  relationship: {
    source: ResourceIdentity;
    target: ResourceIdentity;
    kind: string;
    category: string;
  };
  state: string;
  evidence_ids: string[];
}

export interface ImpactPath {
  resources: ResourceIdentity[];
  relationships: {
    source: ResourceIdentity;
    target: ResourceIdentity;
    kind: string;
    category: string;
  }[];
}

export interface AnswerEvidence {
  id: string;
  source: {
    provider: string;
    collector: string;
  };
  observed_at: string;
  observation_type: string;
}

export interface ExplanationFact {
  path: ImpactPath;
  relationships: AnswerRelationship[];
  evidence_ids: string[];
}

export interface ChangeAssessment {
  change_type: ChangeType;
  impact_nature: string;
  assumptions: string[];
  limitations: string[];
}

export interface AnalysisCompleteness {
  is_complete: boolean;
  status: "COMPLETE" | "PARTIAL" | "DEGRADED" | string;
  reasons?: string[];
}

export interface DiagnosticItem {
  code: string;
  severity: "INFO" | "WARNING" | "ERROR" | string;
  message: string;
  relevance?: string;
  completeness_impact?: string;
  evidence_ids?: string[];
}

export type OutputStatus = "COMPLETE" | "PARTIAL" | "DEGRADED" | "UNSPECIFIED" | string;
export type RiskLevel = "LOW" | "MEDIUM" | "HIGH" | "CRITICAL" | "UNSPECIFIED" | string;
export type ConfidenceLevel = "LOW" | "MEDIUM" | "HIGH" | "UNSPECIFIED" | string;
export type ReasonCategory =
  | "EXPOSURE"
  | "PROPAGATION"
  | "RELATIONSHIP"
  | "EVIDENCE"
  | "UNCERTAINTY"
  | "LIMITATION"
  | "UNSPECIFIED"
  | string;
export type RecommendationPriority = "LOW" | "MEDIUM" | "HIGH" | "CRITICAL" | "UNSPECIFIED" | string;
export type RecommendationCategory =
  | "VALIDATION"
  | "MONITORING"
  | "ISOLATION"
  | "ROLLBACK"
  | "DEPENDENCY_REVIEW"
  | "TESTING"
  | "INVESTIGATION"
  | "UNSPECIFIED"
  | string;

export interface AnalysisMetadata {
  engine_name: string;
  engine_version: string;
  schema_version: string;
}

export interface OutputSummary {
  target: ResourceIdentity;
  status: OutputStatus;
  impacted_count: number;
  direct_count: number;
  indirect_count: number;
  max_depth: number;
  risk_level: RiskLevel;
  risk_score: number;
  confidence_level: ConfidenceLevel;
  confidence_score: number;
  recommendation_count: number;
  warning_count: number;
}

export interface AssemblyWarning {
  code: string;
  message: string;
}

export interface RiskFactor {
  rule_id: string;
  points: number;
  description: string;
}

export interface ComponentRisk {
  resource: ResourceIdentity;
  depth: number;
  impact_type: string;
  score: number;
  level: RiskLevel;
  factors: RiskFactor[];
}

export interface BlastRadiusRisk {
  target: ResourceIdentity;
  score: number;
  level: RiskLevel;
  summary_factors: RiskFactor[];
  components: ComponentRisk[];
}

export interface ConfidenceFactor {
  rule_id: string;
  delta: number;
  description: string;
}

export interface AnalysisConfidence {
  target: ResourceIdentity;
  score: number;
  level: ConfidenceLevel;
  summary: string;
  factors: ConfidenceFactor[];
}

export interface ExplanationReason {
  rule_id: string;
  category: ReasonCategory;
  text: string;
}

export interface EvidenceReference {
  id: string;
  resolved: boolean;
  provider?: string | null;
  collector?: string | null;
  observation_type?: string | null;
  observed_at?: string | null;
}

export interface RelationshipExplanation {
  source: ResourceIdentity;
  target: ResourceIdentity;
  kind: string;
  category: string;
  state: string;
  description: string;
  evidence_ids: string[];
}

export interface PropagationExplanation {
  depth: number;
  chain: ResourceIdentity[];
  relationships: RelationshipExplanation[];
  evidence_references: EvidenceReference[];
  summary: string;
}

export interface ComponentExplanation {
  resource: ResourceIdentity;
  impact_type: string;
  depth: number;
  summary: string;
  reasons: ExplanationReason[];
  paths: PropagationExplanation[];
  relationships: RelationshipExplanation[];
  evidence_references: EvidenceReference[];
}

export interface UncertaintyItem {
  rule_id: string;
  source: string;
  message: string;
}

export interface ImpactExplanation {
  target: ResourceIdentity;
  change_type?: string | null;
  overall_summary: string;
  components: ComponentExplanation[];
  propagations: PropagationExplanation[];
  supporting_evidence: EvidenceReference[];
  uncertainties_and_limitations: UncertaintyItem[];
}

export interface RecommendationTrigger {
  source: string;
  fact: string;
}

export interface RecommendationEvidence {
  evidence_ids: string[];
  rule_references: string[];
}

export interface EngineeringRecommendation {
  rule_id: string;
  category: RecommendationCategory;
  priority: RecommendationPriority;
  title: string;
  action: string;
  triggers: RecommendationTrigger[];
  affected_components: ResourceIdentity[];
  references?: RecommendationEvidence | null;
  uncertainty_note?: string | null;
}

export interface RecommendationSet {
  target: ResourceIdentity;
  summary: string;
  recommendations: EngineeringRecommendation[];
}

export interface AnalysisIntelligence {
  metadata?: AnalysisMetadata | null;
  status: OutputStatus;
  summary?: OutputSummary | null;
  risk?: BlastRadiusRisk | null;
  confidence?: AnalysisConfidence | null;
  explanation?: ImpactExplanation | null;
  recommendations?: RecommendationSet | null;
  warnings: AssemblyWarning[];
}

export interface ImpactAnswer {
  target: ResourceIdentity;
  summary: ImpactSummary;
  impacted_resources: ImpactedResource[];
  relationships: AnswerRelationship[];
  paths: ImpactPath[];
  evidence: AnswerEvidence[];
  explanation_facts: ExplanationFact[];
  change_assessment?: ChangeAssessment;
  completeness?: AnalysisCompleteness;
  diagnostics?: DiagnosticItem[];
  intelligence?: AnalysisIntelligence | null;
}

export interface ApiError {
  error: string;
  code: string;
}

export type RecoveryStatus =
  | "not_started"
  | "diagnosing"
  | "fix_available"
  | "fixing"
  | "recovered"
  | "failed";

export interface DiagnosticStep {
  name: string;
  status: "ok" | "warn" | "failed" | "skipped";
  message: string;
  duration_ms: number;
  details?: Record<string, any>;
}

export interface DiagnosticAnalysis {
  probable_cause: string;
  confidence: "HIGH" | "MEDIUM" | "LOW";
  category: string;
  supporting_evidence: string[];
  recommended_action: string;
  fix_type: string;
  fix_available: boolean;
  mutating: boolean;
  potential_effects?: string;
}

export interface ComponentDiagnosticResult {
  component: string;
  status: string;
  timestamp: string;
  current_error?: string;
  steps: DiagnosticStep[];
  analysis: DiagnosticAnalysis;
}

export interface SystemDiagnoseResponse {
  workspace_id: string;
  timestamp: string;
  component?: string;
  results: Record<string, ComponentDiagnosticResult>;
}

export interface RecoveryRequest {
  component: string;
  action: string;
  confirmed: boolean;
}

export interface RecoveryResponse {
  workspace_id: string;
  component: string;
  action: string;
  status: "recovered" | "failed";
  verified_healthy: boolean;
  message: string;
  duration_ms: number;
  health?: ComponentHealth;
  next_steps?: string;
}

// ── PS-04 Workbook Demo Types ───────────────────────────────────────────────

export interface Ps04Component {
  component_id: string;
  name: string;
  domain: string;
  component_type: string;
  criticality: string;
  version: string;
  owner: string;
}

export interface Ps04Dependency {
  edge_id: string;
  consumer_id: string;
  provider_id: string;
  contract_type: string;
  strength: string;
  evidence: string;
}

export interface Ps04Change {
  change_id: string;
  component_id: string;
  change_type: string;
  description: string;
  urgency: string;
}

export interface Ps04Rule {
  rule: string;
  description: string;
}

export interface Ps04DataQualityWarning {
  kind: string;
  sheet: string;
  record_id: string;
  source_row?: number;
  message: string;
}

export interface Ps04DatasetSummary {
  component_count: number;
  domain_count: number;
  domains: string[];
  dependency_count: number;
  telemetry_count: number;
  change_count: number;
  warnings_count: number;
}

export interface Ps04DatasetResponse {
  workbook_path: string;
  is_custom?: boolean;
  summary?: Ps04DatasetSummary;
  components: Ps04Component[];
  dependencies: Ps04Dependency[];
  changes: Ps04Change[];
  rules: Ps04Rule[];
  warnings: Ps04DataQualityWarning[];
}

export interface Ps04AnalyzeRequest {
  change_id?: string;
  component_id?: string;
  change_type?: string;
}

export interface Ps04EdgeTelemetry {
  edge_id: string;
  observation_count: number;
  first_timestamp?: string;
  last_timestamp?: string;
}

export interface Ps04PathEdge {
  dependency: Ps04Dependency;
  telemetry?: Ps04EdgeTelemetry | null;
}

export interface Ps04Exposure {
  component_id: string;
  component_name: string;
  domain: string;
  component_type: string;
  risk: "High" | "Degraded" | "Uncertain" | string;
  path: string[];
  hops: number;
  is_direct: boolean;
  reason: string;
  recommendation: string;
  path_edges: Ps04PathEdge[];
}

export interface Ps04CriticalPath {
  risk: string;
  path: string[];
  affected_components: string[];
}

export interface Ps04AnalyzeSummary {
  total_exposed: number;
  direct_count: number;
  indirect_count: number;
  max_hops: number;
  high_risk_count: number;
  degraded_risk_count: number;
  uncertain_risk_count: number;
}

export interface Ps04AnalyzeResponse {
  change?: Ps04Change;
  root_component?: Ps04Component;
  summary?: Ps04AnalyzeSummary;
  exposures: Ps04Exposure[];
  critical_path?: Ps04CriticalPath | null;
  rules: Ps04Rule[];
  limitations: string[];
}

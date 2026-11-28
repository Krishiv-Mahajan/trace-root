# WhatBreaks Per-Component Output Contracts

This document specifies the implemented **input contracts, output contracts, guarantees, failure/edge-case behavior, downstream consumers, and code evidence** for every component in the WhatBreaks pipelines.

> [!NOTE]
> All contracts below reflect **current implemented behavior** verified directly in the repository source code and tests—not planned or hypothetical behavior. Where behavior is inferred or not directly covered by tests, it is explicitly flagged.

---

## 1. Pipeline Overview

WhatBreaks operates **two intentionally separate analysis pipelines** (see [architecture.md](./architecture.md) and [contract.md](./contract.md)):

1. **Production Infrastructure Impact Pipeline**: Collects read-only Kubernetes observations, derives evidence-backed relationships, persists authoritative state in PostgreSQL, materializes an in-memory graph in `wb-core-server`, evaluates blast radius via `AnswerEngine`, enriches it with `OutputAssembler` (`RiskEngine`, `ConfidenceEngine`, `ExplainEngine`, `RecommendationEngine`), and serves it through the Go REST API to the React dashboard.
2. **PS-04 Workbook Simulation Pipeline**: Loads `data/PS04_Before_It_Breaks.xlsx`, computes R1–R6 structural exposure via `ps04::ImpactGraph`, enriches paths with workbook telemetry and `select_critical_path`, and exposes `GET /api/v1/ps04/dataset` and `POST /api/v1/ps04/analyze` to the PS-04 Demo UI.

```mermaid
flowchart LR
    subgraph Prod["Production Pipeline"]
        K8s["K8s Collector"] --> Coord["Discovery Coordinator"]
        Coord --> Disc["DiscoveryEngine (Rust)"]
        Disc --> Rec["Reconciler & Store (PG)"]
        Rec --> Mat["Materializer"]
        Mat --> Graph["Graph / Traversal / Impact (Rust)"]
        Graph --> Ans["AnswerEngine (Rust)"]
        Ans --> Out["OutputAssembler (Risk, Confidence, Explain, Recommendations)"]
        Out --> Grpc["AnswerServiceImpl (gRPC)"]
        Grpc --> GoAPI["Go AnswerService & REST API"]
        GoAPI --> Web["React Investigate UI"]
    end

    subgraph PS04["PS-04 Workbook Pipeline (Isolated)"]
        XLSX["load_workbook (xlsx.rs)"] --> IG["ps04::ImpactGraph"]
        XLSX --> Tel["TelemetryEvidence"]
        XLSX --> Diag["data_quality_warnings"]
        IG --> CP["select_critical_path"]
        IG --> PGrpc["Ps04ServiceImpl (gRPC)"]
        Tel --> PGrpc
        CP --> PGrpc
        PGrpc --> PGo["Go PS-04 API"]
        PGo --> PWeb["Ps04DemoPage.tsx"]
    end
```

---

## 2. Production Pipeline Component Contracts

### 2.1 Kubernetes Collector (`internal/collector/k8s`)
- **Responsibility**: Read-only collection of Kubernetes objects and normalization into immutable `Evidence` records.
- **Input contract**: `ClusterID` (required non-empty), `Client` (required K8s REST client), optional `WorkspaceID`, `CollectorID` (default `DefaultCollectorID`), `ScopePolicy`, and `namespaces`.
- **Output contract**: `[]state.Evidence` (or `CollectResult` via `CollectDetailed`), each with UUIDv4 `id`, `EvidenceSource { provider: "kubernetes", collector }`, RFC3339 `observed_at`, `observation_type`, `subject: ResourceIdentity`, and JSON `data` bytes.
- **Guarantees**: Read-only (`get`/`list` only); Secrets are sanitized to `.metadata` and `.data` keys only (values/keys never read or stored).
- **Failure / edge-case behavior**: Missing `ClusterID` or `Client` fails construction (`ErrMissingClusterID`, `ErrMissingClient`). Unreachable API fails `Ping`/`CollectDetailed` without partial mutation.
- **Downstream consumers**: `DefaultCoordinator` (`internal/discovery`).
- **Evidence**: [collector.go](../internal/collector/k8s/collector.go), [evidence.go](../internal/collector/k8s/evidence.go), [secret_safety_test.go](../internal/collector/k8s/secret_safety_test.go).

### 2.2 Discovery Coordinator (`internal/discovery`)
- **Responsibility**: Coordinates reachability probing, collector sweeps, per-cluster mutual exclusion, and handoff to `state.Reconciler`.
- **Input contract**: Registered `ClusterCollector` instances keyed by `clusterID`, and `state.Reconciler`.
- **Output contract**: Discovery sweep result summarizing collected evidence and reconciliation/materialization counts.
- **Guarantees**: Process-local mutex per `clusterID`; concurrent runs on the same cluster fail immediately with `ErrDiscoveryInProgress`, while distinct clusters run independently.
- **Failure / edge-case behavior**: No distributed lock across multiple API processes (explicitly documented in `DefaultCoordinator`); ping failure aborts before reconciliation.
- **Downstream consumers**: Go REST discovery handlers (`internal/api`) and `DefaultReconciler` (`internal/state`).
- **Evidence**: [coordinator.go](../internal/discovery/coordinator.go), [coordinator_test.go](../internal/discovery/coordinator_test.go).

### 2.3 Discovery Engine (`core-engine/src/discovery.rs`)
- **Responsibility**: Applies deterministic rules (`RuntimeConnectionRule`, `ResourceReferenceRule`, `OwnershipRule`) to `Evidence` records to derive candidate relationships.
- **Input contract**: Slice of `Evidence` records (`id`, `source`, `observed_at`, `observation_type`, `subject`, `data`).
- **Output contract**: `Vec<DiscoveryResult>` — each item is one of `Discovered(DiscoveredRelationship { relationship, supporting_evidence })`, `Insufficient`, `Conflict`, or `Invalid`.
- **Guarantees**: Deterministic; every `DiscoveredRelationship` carries at least one `EvidenceId`; absence of evidence never produces a relationship.
- **Failure / edge-case behavior**: Ambiguous or incomplete observations yield `Insufficient`, `Conflict`, or `Invalid` rather than failing the batch.
- **Downstream consumers**: `DiscoveryServiceImpl::run_discovery` (`core-engine-server`) and `DefaultReconciler` (`internal/state`).
- **Evidence**: [discovery.rs](../core-engine/src/discovery.rs), [discovery_service_test.rs](../core-engine-server/tests/discovery_service_test.rs).

### 2.4 State Reconciler & Store (`internal/state/reconciler.go`, `store.go`, `postgres_store.go`)
- **Responsibility**: Persists authoritative workspace state (resources, immutable evidence, relationships, provenance, diagnostics, conflicts) with run-generation checks.
- **Input contract**: `ObservationBatch` (`workspace_id`, `cluster_id`, `generation`/authority metadata, normalized evidence).
- **Output contract**: `ReconciliationResult` (`workspace_id`, counts of created/updated/total resources & relationships, `conflicts_count`, `stale`, `generation`) and persisted `AssembledState` retrievable via `LoadAssembledState`.
- **Guarantees**: Strict `workspace_id` tenant isolation; evidence is immutable; missing observation never deletes a resource (`Inactive` state does not exist); stale runs older than authoritative generation are rejected (`ErrStaleCollectionRunIgnored`, `Stale: true`).
- **Failure / edge-case behavior**: Transaction rolls back on DB error; incomplete recovery blocks operations with `ErrWorkspaceRecoveryRequired`.
- **Downstream consumers**: `Materializer` (`internal/state`), `AnswerService` integrity checker (`internal/answer`).
- **Evidence**: [reconciler.go](../internal/state/reconciler.go), [store.go](../internal/state/store.go), [postgres_store.go](../internal/state/postgres_store.go), [reconciliation_authority_test.go](../internal/state/reconciliation_authority_test.go).

### 2.5 State Materializer (`internal/state/materializer.go`)
- **Responsibility**: Loads `AssembledState` from `Store` and pushes it into Rust `AnswerServiceImpl::load_state` under per-workspace concurrency control.
- **Input contract**: `workspaceID` (non-empty string), `Store`, and `CoreLoader` gRPC client.
- **Output contract**: `*corev1.LoadStateResponse` (`workspace_id`, `relationships_loaded`, `evidence_loaded`, `provenance_links_loaded`).
- **Guarantees**: Per-workspace channel semaphore serializes materialization for the same `workspaceID` while allowing distinct workspaces to materialize concurrently, preventing stale snapshots from overwriting newer ones.
- **Failure / edge-case behavior**: Context cancellation aborts lock wait; gRPC or store errors propagate without releasing stale state silently.
- **Downstream consumers**: `AnswerServiceImpl` (`core-engine-server`).
- **Evidence**: [materializer.go](../internal/state/materializer.go), [materializer_test.go](../internal/state/materializer_test.go).

### 2.6 Graph (`core-engine/src/graph.rs`)
- **Responsibility**: In-memory directional graph indexing `ResourceIdentity` nodes and `Relationship` edges (`source --kind--> target`), plus observed resources and diagnostics.
- **Input contract**: `ResourceIdentity` nodes, `Relationship` edges, and `Diagnostic` items.
- **Output contract**: Immutable query methods for outgoing/incoming relationships, observed resources, and diagnostics.
- **Guarantees**: Identity-based deduplication; preserves directionality (`source -> target`); deterministic iteration order when queried by downstream engines.
- **Failure / edge-case behavior**: Empty graph returns empty neighbor sets; duplicate additions are idempotent.
- **Downstream consumers**: `Traversal`, `ImpactEngine`, `AnswerEngine`.
- **Evidence**: [graph.rs](../core-engine/src/graph.rs).

### 2.7 Traversal (`core-engine/src/traversal.rs`)
- **Responsibility**: Bounded, cycle-safe BFS reachability over `Graph` for a given `TraversalDirection` (`Outgoing` or `Incoming`) and `max_depth`.
- **Input contract**: `&Graph`, start `ResourceIdentity`, `TraversalDirection`, `max_depth: usize`.
- **Output contract**: `TraversalResult` containing `Vec<TraversalNode { resource, depth }>` (start resource at `depth = 0`) and traversed edges/paths.
- **Guarantees**: Cycle & self-loop safe via visited set; deterministic ordering by `depth` ascending, then `(provider, resource_type, provider_id)` ascending; read-only borrow of `&Graph`.
- **Failure / edge-case behavior**: `max_depth == 0` or unknown start node yields no downstream nodes.
- **Downstream consumers**: `ImpactEngine`.
- **Evidence**: [traversal.rs](../core-engine/src/traversal.rs).

### 2.8 Impact Engine (`core-engine/src/impact.rs`)
- **Responsibility**: Filters graph traversal by v1 impact-propagation policy (`DEPENDS_ON`, `CALLS`, `READS_FROM`, `WRITES_TO` propagate; `OWNS`, `RUNS_ON`, `AUTHORIZES`, `ROUTES_TO`, and unmapped kinds do not) and computes candidate blast radius.
- **Input contract**: `&Graph`, `ImpactRequest { target, direction, max_depth, proposed_change }`.
- **Output contract**: `ImpactResult` containing `impacted: Vec<ImpactedResource { resource, depth, impact_type, impact_reason }>`, `paths`, and `ChangeAssessment`.
- **Guarantees**: Target resource is never included in `impacted` (even with self-loops); deterministic ordering (`depth` ascending, canonical identity ascending); never computes confidence or risk scores.
- **Failure / edge-case behavior**: Non-propagating edges act as hard traversal boundaries; zero reachable propagating edges yields empty `impacted`.
- **Downstream consumers**: `AnswerEngine`.
- **Evidence**: [impact.rs](../core-engine/src/impact.rs).

### 2.9 Relationship State Derivation (`core-engine/src/history.rs`)
- **Responsibility**: Derives operational state (`Supported` vs `Unknown`) from provenance observations for each `Relationship`.
- **Input contract**: `Relationship`, `&ProvenanceStore`, `&[Evidence]`.
- **Output contract**: `RelationshipHistory` with `state() -> RelationshipState` (`Supported` if `>= 1` valid observation, else `Unknown`).
- **Guarantees**: Never infers inactivity (`Inactive` does not exist in v1); chronologically sorted, deduplicated observations.
- **Failure / edge-case behavior**: Empty observation history yields `RelationshipState::Unknown` rather than assuming absence.
- **Downstream consumers**: `AnswerEngine`.
- **Evidence**: [history.rs](../core-engine/src/history.rs).

### 2.10 Answer Engine (`core-engine/src/answer.rs`)
- **Responsibility**: Orchestrates `ImpactEngine`, `ProvenanceStore`, `RelationshipStateDerivation`, diagnostics, and completeness into the authoritative `ImpactAnswer`.
- **Input contract**: `&Graph`, `&ProvenanceStore`, `&[Evidence]`, `AnswerRequest`.
- **Output contract**: `ImpactAnswer` containing `target`, `summary: ImpactSummary`, `impacted_resources`, `relationships: Vec<AnswerRelationship>`, `paths: Vec<ImpactPath>`, `evidence: Vec<AnswerEvidence>`, `explanation_facts: Vec<ExplanationFact>`, `change_assessment`, `completeness: AnalysisCompleteness`, and `diagnostics: Vec<Diagnostic>`.
- **Guarantees**: Authoritative single source of truth for downstream intelligence; deterministic ordering; `ExplanationFact.evidence_ids` aggregates unique evidence IDs along each path's relationships.
- **Failure / edge-case behavior**: Unobserved target or missing scope sets `completeness.is_complete = false` (`Partial` or `Degraded`) rather than failing silently.
- **Downstream consumers**: `OutputAssembler` (`RiskEngine`, `ConfidenceEngine`, `ExplainEngine`, `RecommendationEngine`), `AnswerServiceImpl`.
- **Evidence**: [answer.rs](../core-engine/src/answer.rs).

### 2.11 Risk Engine (`core-engine/src/risk.rs`)
- **Responsibility**: Computes deterministic, rule-based structural exposure scores (`0..=100`) and tiers (`LOW`, `MEDIUM`, `HIGH`, `CRITICAL`) per impacted component and overall.
- **Input contract**: `&ImpactAnswer`.
- **Output contract**: `BlastRadiusRisk { target, score, level, summary_factors, components: Vec<ComponentRisk> }`.
- **Guarantees**: Pure function of `ImpactAnswer` (never traverses graph, never reads `ConfidenceEngine`); emits neutral `R-DEP-UNAVAILABLE (+0)` factor because production `Relationship` lacks Hard/Soft/Unknown criticality; scores clamped `0..=100`; deterministic sort (`score desc`, `depth asc`, canonical identity `asc`).
- **Failure / edge-case behavior**: Zero impacted resources yields `0` (`Complete`), `10` (`Partial`), or `25` (`Degraded`).
- **Downstream consumers**: `OutputAssembler`, `RecommendationEngine`.
- **Evidence**: [risk.rs](../core-engine/src/risk.rs).

### 2.12 Confidence Engine (`core-engine/src/confidence.rs`)
- **Responsibility**: Evaluates evidential support and analysis completeness (`0..=100`; `LOW 0–39`, `MEDIUM 40–74`, `HIGH 75–100`).
- **Input contract**: `&ImpactAnswer`.
- **Output contract**: `AnalysisConfidence { target, score, level, summary, factors: Vec<ConfidenceFactor> }`.
- **Guarantees**: Orthogonal to `RiskEngine` and impact scale; no wall-clock or randomness; `known_evidence_ids` `HashSet` prevents duplicate evidence IDs from inflating score; `C-REL-UNKNOWN` enforces minimum `5`-point penalty when any `Unknown` relationship exists.
- **Failure / edge-case behavior**: Missing `explanation_facts` or unbacked facts apply `-10`; target/blast-radius `Error`/`Warning` diagnostics apply bounded penalties (`-20`/`-10`); clamped `0..=100`.
- **Downstream consumers**: `OutputAssembler`, `RecommendationEngine`.
- **Evidence**: [confidence.rs](../core-engine/src/confidence.rs).

### 2.13 Explanation Engine (`core-engine/src/explain.rs`)
- **Responsibility**: Converts `ImpactAnswer` into structured, hedged, traceable explanations and uncertainty items.
- **Input contract**: `&ImpactAnswer`.
- **Output contract**: `ImpactExplanation { target, change_type, overall_summary, components, propagations, supporting_evidence, uncertainties_and_limitations }`.
- **Guarantees**: Never performs independent traversal or fabricates dependency criticality; resolves `EvidenceReference`s against `answer.evidence` and marks missing IDs `resolved: false`; deterministic ordering.
- **Failure / edge-case behavior**: Partial/Degraded zero-impact results explicitly avoid claiming zero real-world risk.
- **Downstream consumers**: `OutputAssembler`, `RecommendationEngine`.
- **Evidence**: [explain.rs](../core-engine/src/explain.rs).

### 2.14 Recommendation Engine (`core-engine/src/recommendations.rs`)
- **Responsibility**: Produces deduplicated, priority-ordered engineering actions grounded in `ImpactAnswer`, `BlastRadiusRisk`, `AnalysisConfidence`, and `ImpactExplanation`.
- **Input contract**: `&ImpactAnswer`, `&BlastRadiusRisk`, `&AnalysisConfidence`, `&ImpactExplanation`.
- **Output contract**: `RecommendationSet { target, summary, recommendations: Vec<EngineeringRecommendation> }` sorted by `(priority desc, category asc, rule_id asc)`.
- **Guarantees**: Rule-ID deduplicated; affected components, evidence IDs, and triggers canonically sorted; never fabricates components or telemetry.
- **Failure / edge-case behavior**: Low confidence or incomplete coverage prioritizes investigation/validation recommendations with explicit `uncertainty_note`.
- **Downstream consumers**: `OutputAssembler`.
- **Evidence**: [recommendations.rs](../core-engine/src/recommendations.rs).

### 2.15 Output Assembler (`core-engine/src/output.rs`)
- **Responsibility**: Orchestrates `RiskEngine`, `ConfidenceEngine`, `ExplainEngine`, and `RecommendationEngine` around `ImpactAnswer` and runs non-destructive consistency checks.
- **Input contract**: `ImpactAnswer`.
- **Output contract**: `AnalysisOutput { metadata, status, summary: OutputSummary, answer, risk, confidence, explanation, recommendations, warnings: Vec<AssemblyWarning> }`.
- **Guarantees**: Deterministic metadata (static crate version, no timestamps); `AssemblyWarning`s are sorted and deduplicated and never mutate or suppress underlying engine results.
- **Failure / edge-case behavior**: Any target/component/summary mismatch between sub-engines is surfaced as an `AssemblyWarning` rather than failing the response.
- **Downstream consumers**: `AnswerServiceImpl` (`core-engine-server`).
- **Evidence**: [output.rs](../core-engine/src/output.rs).

### 2.16 Rust gRPC Server & Go Platform API (`core-engine-server/src/service.rs`, `convert.rs`, `internal/answer`, `internal/api`)
- **Responsibility**: Translates `AnalysisOutput` ↔ `AnalyzeImpactResponse` (protobuf field `intelligence = 11` additive alongside fields `1–10`) and exposes `POST /api/v1/impact` with workspace integrity, CSRF, and rate-limit enforcement.
- **Input contract**: `AnalyzeImpactRequest` (`target: ResourceIdentity`, `direction`, `max_depth`, `workspace_id`, optional `proposed_change`).
- **Output contract**: JSON `ImpactAnswer` (`internal/answer/types.go`) containing base fields plus optional `intelligence: *AnalysisIntelligence`.
- **Guarantees**: Workspace integrity checker fails closed if missing in production or if legacy un-migrated state exists; unmaterialized workspace returns `FailedPrecondition` (`503` / `CORE_UNAVAILABLE` or mapped error).
- **Failure / edge-case behavior**: Unknown proto enums map to `UNSPECIFIED` or `UNKNOWN(n)` rather than panicking; invalid request fields return `400 VALIDATION_ERROR`.
- **Downstream consumers**: React frontend (`web/src/api/client.ts` -> `InvestigatePage.tsx`).
- **Evidence**: [service.rs](../core-engine-server/src/service.rs), [convert.rs](../core-engine-server/src/convert.rs), [internal/answer/service.go](../internal/answer/service.go).

### 2.17 React Investigation UI (`web/src/components/InvestigatePage.tsx`, `InvestigationOverview.tsx`, `ComponentInvestigationDetail.tsx`, `IntelligencePanels.tsx`)
- **Responsibility**: Renders the interactive investigation workflow (`Select change → Overview → Affected Components & Detail → Action Plan → Topology / Evidence`).
- **Input contract**: `ImpactAnswer` JSON from `POST /api/v1/impact`, plus `ResourceItem[]` and `DependencyRelationship[]` for exploration mode.
- **Output contract**: Visual UI state; pure view-model joiners (`buildAffectedComponentModels`, `computeRiskDistribution`, `filterAndSortComponents`, `groupRecommendationsByCategory` in `investigationHelpers.ts`).
- **Guarantees**: Never re-computes graph traversal or fabricates missing risk/confidence/evidence values; displays explicit warnings when `completeness.is_complete == false` or evidence is unresolved.
- **Failure / edge-case behavior**: Stale `answer` is cleared when target resource, `changeType`, or `clusterId` changes; offline backend surfaces error banner rather than blanking.
- **Downstream consumers**: End user (engineer).
- **Evidence**: [InvestigatePage.tsx](../web/src/components/InvestigatePage.tsx), [investigationHelpers.ts](../web/src/components/investigationHelpers.ts), [investigationHelpers.test.ts](../web/src/components/investigationHelpers.test.ts).

---

## 3. PS-04 Workbook Simulation Pipeline Contracts

### 3.1 Workbook Loader (`core-engine/src/ps04/xlsx.rs`)
- **Responsibility**: Parses `Components`, `Dependencies`, `Telemetry`, `Changes`, and `Rules` worksheets from an `.xlsx` workbook by header name.
- **Input contract**: Path to `.xlsx` file (feature-gated behind `ps04-xlsx`).
- **Output contract**: `Result<WorkbookData, ImportError>` with typed `components`, `dependencies`, `telemetry`, `changes`, and `rules`.
- **Guarantees**: Required row IDs and component references are validated; blank optional fields preserve `None` (`Unknown` strength/blank contract); telemetry rows do not synthesize graph edges.
- **Failure / edge-case behavior**: Missing file, missing required sheet/column, duplicate IDs, or invalid endpoint references return `ImportError`.
- **Downstream consumers**: `ImpactGraph`, `TelemetryEvidence`, `data_quality_warnings`, `inferred_links`, `compare_datasets`, `Ps04ServiceImpl`.
- **Evidence**: [xlsx.rs](../core-engine/src/ps04/xlsx.rs), [ps04_xlsx.rs](../core-engine/tests/ps04_xlsx.rs).

### 3.2 PS-04 Data Quality Diagnostics (`core-engine/src/ps04/diagnostics.rs`)
- **Responsibility**: Audits an imported `WorkbookData` for structural and telemetry quality issues without mutating data.
- **Input contract**: `&WorkbookData`.
- **Output contract**: `Vec<DataQualityWarning<'_>>` (`kind`, `sheet`, `record_id`, `source_row`, `message`) covering `MissingValue`, `UnknownStrength`, `ConflictingStrength`, `UnknownComponent`, `UnknownEdge`, `EdgeEndpointMismatch`, `AmbiguousDependency`, `UndeclaredDependency`, `NoTelemetry`.
- **Guarantees**: Read-only; preserves original declared edges and telemetry rows.
- **Failure / edge-case behavior**: Never errors; returns empty vector if workbook has no quality issues.
- **Downstream consumers**: `Ps04ServiceImpl::get_dataset`, `Ps04ServiceImpl::analyze_change` (for `NoTelemetry` count).
- **Evidence**: [diagnostics.rs](../core-engine/src/ps04/diagnostics.rs), [ps04_diagnostics.rs](../core-engine/tests/ps04_diagnostics.rs).

### 3.3 PS-04 Telemetry Provenance (`core-engine/src/ps04/telemetry.rs`)
- **Responsibility**: Matches `Observation` rows to declared `Dependency` edges without modifying graph topology.
- **Input contract**: `&[Dependency]`, `&[Observation]`.
- **Output contract**: `TelemetryEvidence<'a>` providing `for_edge(edge_id) -> Option<&EdgeTelemetry>` (`observation_count`, `first_timestamp`, `last_timestamp`, `source_rows`) and `unmatched() -> &[&Observation]`.
- **Guarantees**: Ambiguous `(consumer_id, provider_id)` pairs without `edge_id` or `edge_id` with mismatched endpoints stay `unmatched`.
- **Failure / edge-case behavior**: Unmatched or blank-timestamp rows do not fail construction.
- **Downstream consumers**: `Ps04ServiceImpl::analyze_change` (attaches per-edge telemetry and `summarize_scenario_telemetry`).
- **Evidence**: [telemetry.rs](../core-engine/src/ps04/telemetry.rs), [ps04_telemetry.rs](../core-engine/tests/ps04_telemetry.rs).

### 3.4 PS-04 Inferred Links (`core-engine/src/ps04/inference.rs`)
- **Responsibility**: Identifies candidate undeclared `(consumer_id, provider_id)` pairs supported by `status == "OK"` and `calls > 0` telemetry.
- **Input contract**: `&WorkbookData`.
- **Output contract**: `Vec<InferredLink<'_>>` (`evidence: Evidence::Inferred`, `strength: Strength::Unknown`, `contract_type: None`, `observations`).
- **Guarantees**: Read-only; leaves `WorkbookData.dependencies` intact; deterministic sort by `source_row`.
- **Failure / edge-case behavior**: Returns empty vector when no undeclared `OK` pairs exist (confirmed on `PS04_Before_It_Breaks.xlsx`).
- **Downstream consumers**: Currently **tests only** (`ps04_inference.rs`); intentionally not wired into `ImpactGraph` or `Ps04ServiceImpl`.
- **Evidence**: [inference.rs](../core-engine/src/ps04/inference.rs), [ps04_inference.rs](../core-engine/tests/ps04_inference.rs).

### 3.5 PS-04 Impact Graph (`core-engine/src/ps04/impact.rs`)
- **Responsibility**: Evaluates PS-04 rules R1–R6 (`provider -> consumer` propagation, first-hop R2 contract matching, R3 multi-hop relaxation, R4 edge risk, R5 weakest-edge / strongest-path selection).
- **Input contract**: Component IDs, `&[Dependency]`, target `component_id: &str`, `ChangeType`.
- **Output contract**: `Result<Vec<Exposure>, UnknownComponent>` — root at `hops = 0, risk = High, path = []`; each exposed dependent with `risk` (`High | Degraded | Uncertain`), `path: Vec<edge_id>`, `hops`, `reason`, `recommendation`, `confidence: None`.
- **Guarantees**: Cycle-safe; deterministic tie-breaking (strongest risk, then fewest hops, then lexicographic `edge_id`); sorted by `component_id`.
- **Failure / edge-case behavior**: Unknown target returns `Err(UnknownComponent)`; zero qualifying dependents returns root-only `Vec<Exposure>` (`len == 1`).
- **Downstream consumers**: `select_critical_path`, `ps04-export`, `Ps04ServiceImpl`.
- **Evidence**: [impact.rs](../core-engine/src/ps04/impact.rs), [ps04_impact.rs](../core-engine/tests/ps04_impact.rs), [ps04_rules_validation.rs](../core-engine/tests/ps04_rules_validation.rs).

### 3.6 PS-04 Critical Path Selector (`core-engine/src/ps04/critical_path.rs`)
- **Responsibility**: Selects the single highest-priority non-root propagation path from `ImpactGraph` outputs.
- **Input contract**: `&[Exposure]`.
- **Output contract**: `Option<CriticalPath<'_>>` (`risk`, `path: &[String]`, `affected_components: Vec<&str>`).
- **Guarantees**: Ranks by highest `risk`, then most shared exposed components using `path` as prefix, then longest `hops`, then lexicographic `edge_id`s.
- **Failure / edge-case behavior**: Returns `None` when only root exposure exists (`!row.path.is_empty()` is empty).
- **Downstream consumers**: `Ps04ServiceImpl::analyze_change`, `ps04_critical_path` example.
- **Evidence**: [critical_path.rs](../core-engine/src/ps04/critical_path.rs), [ps04_critical_path.rs](../core-engine/tests/ps04_critical_path.rs).

### 3.7 PS-04 Dataset Diff & Export (`core-engine/src/ps04/diff.rs`, `export.rs`)
- **Responsibility**: `compare_datasets` diffs `Component` and `Dependency` records by ID across two `WorkbookData` structs; `ps04-export` writes per-change JSON and combined `impacts.csv` for all workbook changes.
- **Input contract**: Two `&WorkbookData` values (`diff.rs`), or `<workbook.xlsx> <output-dir>` CLI args (`export.rs`).
- **Output contract**: `DatasetDiff { components: RecordDiff, dependencies: RecordDiff }` (`added`, `removed`, `changed`), or `<change_id>.json` + `impacts.csv`.
- **Guarantees**: Sorted by ID; worksheet order and telemetry ignored in `compare_datasets`; `ps04-export` sanitizes `change_id` filenames.
- **Failure / edge-case behavior**: `ps04-export` errors on missing `change_type` or unsafe `change_id` characters.
- **Downstream consumers**: Offline CLI/comparison workflows (not wired into gRPC/HTTP API).
- **Evidence**: [diff.rs](../core-engine/src/ps04/diff.rs), [export.rs](../core-engine/src/ps04/export.rs), [ps04_dataset_diff.rs](../core-engine/tests/ps04_dataset_diff.rs).

### 3.8 PS-04 Demo Service, REST API, and UI (`core-engine-server/src/ps04_service.rs`, `internal/api/ps04.go`, `web/src/components/Ps04DemoPage.tsx`)
- **Responsibility**: Exposes the PS-04 workbook dataset (`GET /api/v1/ps04/dataset`) and scenario analysis (`POST /api/v1/ps04/analyze`) end-to-end.
- **Input contract**: `AnalyzePs04ChangeRequest` (`change_id`, or `component_id` + `change_type`), backed by `WB_PS04_WORKBOOK_PATH` (default `data/PS04_Before_It_Breaks.xlsx`).
- **Output contract**: `Ps04DatasetResponse` or `Ps04AnalyzeResponse` (`change`, `root_component`, `summary`, `exposures` sorted `hops asc, component_id asc`, `critical_path`, `rules`, `limitations` including path-level telemetry coverage).
- **Guarantees**: Lazy `OnceLock` workbook cache; CSRF-protected `POST`; never alters `ImpactGraph` traversal or production `AnswerEngine`.
- **Failure / edge-case behavior**: Missing workbook returns `503 CORE_UNAVAILABLE` (`FailedPrecondition`); unknown `change_id`/`component_id` returns `404 NOT_FOUND`; invalid `change_type` returns `400 VALIDATION_ERROR`.
- **Downstream consumers**: `Ps04DemoPage.tsx` and `scripts/ps04_benchmark.py`.
- **Evidence**: [ps04_service.rs](../core-engine-server/src/ps04_service.rs), [ps04.go](../internal/api/ps04.go), [ps04_test.go](../internal/api/ps04_test.go), [Ps04DemoPage.tsx](../web/src/components/Ps04DemoPage.tsx).

//! gRPC service implementation for the PS-04 "Before It Breaks" workbook demo.
//!
//! Delegates all ingestion, traversal, telemetry matching, critical path, and
//! diagnostics directly to `wb_core_engine::ps04`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use tonic::{Request, Response, Status};
use wb_core_engine::ps04::critical_path::select_critical_path;
use wb_core_engine::ps04::diagnostics::WarningKind;
use wb_core_engine::ps04::telemetry::TelemetryEvidence;
use wb_core_engine::ps04::{
    load_workbook, load_workbook_from_bytes, Change, ChangeType, Component, ContractType,
    Dependency, Evidence, Exposure, ImpactGraph, Observation, Risk, Strength, WorkbookData,
};
use wb_core_proto::core_v1::ps04_service_server::Ps04Service;
use wb_core_proto::core_v1::{
    AnalyzePs04ChangeRequest, AnalyzePs04ChangeResponse, GetPs04DatasetRequest,
    GetPs04DatasetResponse, ImportPs04WorkbookRequest, Ps04AnalyzeSummary, Ps04Change,
    Ps04Component, Ps04CriticalPath, Ps04DataQualityWarning, Ps04DatasetSummary, Ps04Dependency,
    Ps04EdgeTelemetry, Ps04Exposure, Ps04PathEdge, Ps04Rule, ResetPs04WorkbookRequest,
};

const DEFAULT_WORKBOOK_PATHS: &[&str] = &[
    "data/PS04_Before_It_Breaks.xlsx",
    "../data/PS04_Before_It_Breaks.xlsx",
];

const MAX_WORKBOOK_UPLOAD_BYTES: usize = 10 * 1024 * 1024; // 10 MiB

struct ActiveWorkbookState {
    default_loaded: Option<Result<(String, Arc<WorkbookData>), String>>,
    custom: Option<(String, Arc<WorkbookData>)>,
}

enum WorkbookSource {
    Preloaded {
        default_path: String,
        default_data: Arc<WorkbookData>,
        custom: RwLock<Option<(String, Arc<WorkbookData>)>>,
    },
    LazyEnv {
        explicit_path: Option<PathBuf>,
        state: RwLock<ActiveWorkbookState>,
    },
}

/// Concrete implementation of `wb.core.v1.Ps04Service`.
#[derive(Clone)]
pub struct Ps04ServiceImpl {
    source: Arc<WorkbookSource>,
}

impl Default for Ps04ServiceImpl {
    fn default() -> Self {
        Self::from_env()
    }
}

impl Ps04ServiceImpl {
    /// Create a service that lazily loads `WB_PS04_WORKBOOK_PATH` or the default workbook path.
    pub fn from_env() -> Self {
        let explicit_path = std::env::var_os("WB_PS04_WORKBOOK_PATH").map(PathBuf::from);
        Self {
            source: Arc::new(WorkbookSource::LazyEnv {
                explicit_path,
                state: RwLock::new(ActiveWorkbookState {
                    default_loaded: None,
                    custom: None,
                }),
            }),
        }
    }

    /// Create a service pointing at a specific workbook path.
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Self {
            source: Arc::new(WorkbookSource::LazyEnv {
                explicit_path: Some(path.into()),
                state: RwLock::new(ActiveWorkbookState {
                    default_loaded: None,
                    custom: None,
                }),
            }),
        }
    }

    /// Create a service backed by an already-loaded `WorkbookData` (useful for tests).
    pub fn from_workbook(path: impl Into<String>, data: WorkbookData) -> Self {
        Self {
            source: Arc::new(WorkbookSource::Preloaded {
                default_path: path.into(),
                default_data: Arc::new(data),
                custom: RwLock::new(None),
            }),
        }
    }

    fn load_default_from_disk(explicit_path: &Option<PathBuf>) -> Result<(String, Arc<WorkbookData>), String> {
        let candidate: PathBuf = if let Some(p) = explicit_path {
            p.clone()
        } else {
            DEFAULT_WORKBOOK_PATHS
                .iter()
                .map(Path::new)
                .find(|p| p.exists())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(DEFAULT_WORKBOOK_PATHS[0]))
        };
        load_workbook(&candidate)
            .map(|wb| (candidate.display().to_string(), Arc::new(wb)))
            .map_err(|e| {
                format!(
                    "failed to load PS-04 workbook '{}': {e}",
                    candidate.display()
                )
            })
    }

    fn get_workbook_snapshot(&self) -> Result<(String, bool, Arc<WorkbookData>), Status> {
        match self.source.as_ref() {
            WorkbookSource::Preloaded {
                default_path,
                default_data,
                custom,
            } => {
                let guard = custom
                    .read()
                    .map_err(|_| Status::internal("workbook lock poisoned"))?;
                if let Some((path, data)) = guard.as_ref() {
                    Ok((path.clone(), true, Arc::clone(data)))
                } else {
                    Ok((default_path.clone(), false, Arc::clone(default_data)))
                }
            }
            WorkbookSource::LazyEnv {
                explicit_path,
                state,
            } => {
                {
                    let guard = state
                        .read()
                        .map_err(|_| Status::internal("workbook lock poisoned"))?;
                    if let Some((path, data)) = guard.custom.as_ref() {
                        return Ok((path.clone(), true, Arc::clone(data)));
                    }
                    if let Some(res) = guard.default_loaded.as_ref() {
                        return match res {
                            Ok((path, data)) => Ok((path.clone(), false, Arc::clone(data))),
                            Err(msg) => Err(Status::failed_precondition(msg.clone())),
                        };
                    }
                }

                let loaded = Self::load_default_from_disk(explicit_path);
                let mut guard = state
                    .write()
                    .map_err(|_| Status::internal("workbook lock poisoned"))?;
                if let Some((path, data)) = guard.custom.as_ref() {
                    return Ok((path.clone(), true, Arc::clone(data)));
                }
                let res_ref = guard.default_loaded.get_or_insert(loaded);
                match res_ref {
                    Ok((path, data)) => Ok((path.clone(), false, Arc::clone(data))),
                    Err(msg) => Err(Status::failed_precondition(msg.clone())),
                }
            }
        }
    }

    fn set_custom_workbook(&self, path: String, wb: WorkbookData) -> Result<Arc<WorkbookData>, Status> {
        let arc_wb = Arc::new(wb);
        match self.source.as_ref() {
            WorkbookSource::Preloaded { custom, .. } => {
                let mut guard = custom
                    .write()
                    .map_err(|_| Status::internal("workbook lock poisoned"))?;
                *guard = Some((path, Arc::clone(&arc_wb)));
                Ok(arc_wb)
            }
            WorkbookSource::LazyEnv { state, .. } => {
                let mut guard = state
                    .write()
                    .map_err(|_| Status::internal("workbook lock poisoned"))?;
                guard.custom = Some((path, Arc::clone(&arc_wb)));
                Ok(arc_wb)
            }
        }
    }

    fn clear_custom_workbook(&self) -> Result<(String, Arc<WorkbookData>), Status> {
        match self.source.as_ref() {
            WorkbookSource::Preloaded {
                default_path,
                default_data,
                custom,
            } => {
                let mut guard = custom
                    .write()
                    .map_err(|_| Status::internal("workbook lock poisoned"))?;
                *guard = None;
                Ok((default_path.clone(), Arc::clone(default_data)))
            }
            WorkbookSource::LazyEnv {
                explicit_path,
                state,
            } => {
                let mut guard = state
                    .write()
                    .map_err(|_| Status::internal("workbook lock poisoned"))?;
                guard.custom = None;
                if guard.default_loaded.is_none() {
                    guard.default_loaded = Some(Self::load_default_from_disk(explicit_path));
                }
                match guard.default_loaded.as_ref().unwrap() {
                    Ok((path, data)) => Ok((path.clone(), Arc::clone(data))),
                    Err(msg) => Err(Status::failed_precondition(msg.clone())),
                }
            }
        }
    }
}

fn build_dataset_response(path: &str, is_custom: bool, wb: &WorkbookData) -> GetPs04DatasetResponse {
    let domains: BTreeSet<String> = wb
        .components
        .iter()
        .filter_map(|c| c.domain.clone())
        .filter(|d| !d.is_empty())
        .collect();

    let warnings = wb.data_quality_warnings();

    let mut components: Vec<Ps04Component> =
        wb.components.iter().map(component_to_proto).collect();
    components.sort_by(|a, b| a.component_id.cmp(&b.component_id));

    let mut dependencies: Vec<Ps04Dependency> =
        wb.dependencies.iter().map(dependency_to_proto).collect();
    dependencies.sort_by(|a, b| a.edge_id.cmp(&b.edge_id));

    let mut changes: Vec<Ps04Change> = wb.changes.iter().map(change_to_proto).collect();
    changes.sort_by(|a, b| a.change_id.cmp(&b.change_id));

    let rules: Vec<Ps04Rule> = wb.rules.iter().map(rule_to_proto).collect();

    let proto_warnings: Vec<Ps04DataQualityWarning> = warnings
        .iter()
        .map(|w| Ps04DataQualityWarning {
            kind: format!("{:?}", w.kind),
            sheet: w.sheet.to_string(),
            record_id: w.record_id.to_string(),
            source_row: w.source_row.unwrap_or(0) as u32,
            has_source_row: w.source_row.is_some(),
            message: w.message.clone(),
        })
        .collect();

    let summary = Ps04DatasetSummary {
        component_count: wb.components.len() as u32,
        domain_count: domains.len() as u32,
        domains: domains.into_iter().collect(),
        dependency_count: wb.dependencies.len() as u32,
        telemetry_count: wb.telemetry.len() as u32,
        change_count: wb.changes.len() as u32,
        warnings_count: proto_warnings.len() as u32,
    };

    GetPs04DatasetResponse {
        workbook_path: path.to_string(),
        summary: Some(summary),
        components,
        dependencies,
        changes,
        rules,
        warnings: proto_warnings,
        is_custom,
    }
}

#[tonic::async_trait]
impl Ps04Service for Ps04ServiceImpl {
    async fn get_dataset(
        &self,
        _request: Request<GetPs04DatasetRequest>,
    ) -> Result<Response<GetPs04DatasetResponse>, Status> {
        let (path, is_custom, wb) = self.get_workbook_snapshot()?;
        Ok(Response::new(build_dataset_response(&path, is_custom, wb.as_ref())))
    }

    async fn import_workbook(
        &self,
        request: Request<ImportPs04WorkbookRequest>,
    ) -> Result<Response<GetPs04DatasetResponse>, Status> {
        let req = request.into_inner();
        let filename = req.filename.trim();
        let display_name = if filename.is_empty() {
            "imported-workbook.xlsx".to_string()
        } else {
            Path::new(filename)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("imported-workbook.xlsx")
                .to_string()
        };

        if !display_name.to_ascii_lowercase().ends_with(".xlsx") {
            return Err(Status::invalid_argument(
                "only .xlsx workbook files are supported",
            ));
        }
        if req.content.is_empty() {
            return Err(Status::invalid_argument("uploaded workbook file is empty"));
        }
        if req.content.len() > MAX_WORKBOOK_UPLOAD_BYTES {
            return Err(Status::invalid_argument(format!(
                "workbook exceeds maximum allowed size of {} bytes",
                MAX_WORKBOOK_UPLOAD_BYTES
            )));
        }

        // Parse & validate BEFORE mutating active state so failed imports never corrupt it.
        let wb = load_workbook_from_bytes(&req.content, &display_name)
            .map_err(|e| Status::invalid_argument(format!("invalid PS-04 workbook: {e}")))?;

        let arc_wb = self.set_custom_workbook(display_name.clone(), wb)?;
        Ok(Response::new(build_dataset_response(
            &display_name,
            true,
            arc_wb.as_ref(),
        )))
    }

    async fn reset_workbook(
        &self,
        _request: Request<ResetPs04WorkbookRequest>,
    ) -> Result<Response<GetPs04DatasetResponse>, Status> {
        let (path, wb) = self.clear_custom_workbook()?;
        Ok(Response::new(build_dataset_response(&path, false, wb.as_ref())))
    }

    async fn analyze_change(
        &self,
        request: Request<AnalyzePs04ChangeRequest>,
    ) -> Result<Response<AnalyzePs04ChangeResponse>, Status> {
        let req = request.into_inner();
        let (_, _, wb_arc) = self.get_workbook_snapshot()?;
        let wb = wb_arc.as_ref();

        let (selected_change, target_id, change_type) = resolve_change_request(wb, &req)?;

        let comp_map: HashMap<&str, &Component> = wb
            .components
            .iter()
            .map(|c| (c.component_id.as_str(), c))
            .collect();

        let root_comp = comp_map
            .get(target_id.as_str())
            .ok_or_else(|| Status::not_found(format!("unknown PS-04 component '{target_id}'")))?;

        let dep_map: HashMap<&str, &Dependency> = wb
            .dependencies
            .iter()
            .map(|d| (d.edge_id.as_str(), d))
            .collect();

        let graph = ImpactGraph::new(
            wb.components.iter().map(|c| c.component_id.as_str()),
            &wb.dependencies,
        );

        let mut raw_exposures = graph
            .analyze(&target_id, change_type)
            .map_err(|e| Status::not_found(e.to_string()))?;

        // Deterministic ordering: hops ascending (root=0 first), then component_id ascending.
        raw_exposures.sort_by(|a, b| {
            a.hops
                .cmp(&b.hops)
                .then_with(|| a.component_id.cmp(&b.component_id))
        });

        let telemetry_ev = TelemetryEvidence::new(&wb.dependencies, &wb.telemetry);
        let crit = select_critical_path(&raw_exposures);

        let mut direct_count = 0u32;
        let mut indirect_count = 0u32;
        let mut max_hops = 0u32;
        let mut high_risk_count = 0u32;
        let mut degraded_risk_count = 0u32;
        let mut uncertain_risk_count = 0u32;

        let mut exposures = Vec::with_capacity(raw_exposures.len());
        for exp in &raw_exposures {
            if exp.hops > 0 {
                if exp.hops == 1 {
                    direct_count += 1;
                } else {
                    indirect_count += 1;
                }
                max_hops = max_hops.max(exp.hops as u32);
                match exp.risk {
                    Risk::High => high_risk_count += 1,
                    Risk::Degraded => degraded_risk_count += 1,
                    Risk::Uncertain => uncertain_risk_count += 1,
                }
            }

            let comp = comp_map.get(exp.component_id.as_str());
            let path_edges: Vec<Ps04PathEdge> = exp
                .path
                .iter()
                .filter_map(|edge_id| {
                    let dep = dep_map.get(edge_id.as_str())?;
                    let tel = telemetry_ev.for_edge(edge_id).map(|t| Ps04EdgeTelemetry {
                        edge_id: t.edge_id.to_string(),
                        observation_count: t.observation_count as u32,
                        first_timestamp: t.first_timestamp.unwrap_or_default().to_string(),
                        last_timestamp: t.last_timestamp.unwrap_or_default().to_string(),
                    });
                    Some(Ps04PathEdge {
                        dependency: Some(dependency_to_proto(dep)),
                        telemetry: tel,
                    })
                })
                .collect();

            exposures.push(Ps04Exposure {
                component_id: exp.component_id.clone(),
                component_name: comp
                    .and_then(|c| c.name.clone())
                    .unwrap_or_else(|| exp.component_id.clone()),
                domain: comp.and_then(|c| c.domain.clone()).unwrap_or_default(),
                component_type: comp
                    .and_then(|c| c.component_type.clone())
                    .unwrap_or_default(),
                risk: exp.risk.as_str().to_string(),
                path: exp.path.clone(),
                hops: exp.hops as u32,
                is_direct: exp.hops == 1,
                reason: exp.reason.clone(),
                recommendation: exp.recommendation.clone(),
                path_edges,
            });
        }

        let critical_path = crit.map(|cp| Ps04CriticalPath {
            risk: cp.risk.as_str().to_string(),
            path: cp.path.iter().map(|s| s.to_string()).collect(),
            affected_components: cp
                .affected_components
                .iter()
                .map(|s| s.to_string())
                .collect(),
        });

        let mut limitations = vec![
            "R6: Outputs represent simulated structural risk exposure, not guaranteed real-world outage predictions."
                .to_string(),
        ];
        if direct_count == 0 && indirect_count == 0 {
            limitations.push(
                "Zero downstream dependents exposed under R1–R2 rules; this does not guarantee zero operational risk if unmodeled clients exist."
                    .to_string(),
            );
        }
        if uncertain_risk_count > 0 {
            limitations.push(format!(
                "{uncertain_risk_count} exposed component(s) have Uncertain risk due to Unknown dependency strength or Inferred/missing evidence."
            ));
        }
        let no_tel_count = wb
            .data_quality_warnings()
            .into_iter()
            .filter(|w| w.kind == WarningKind::NoTelemetry)
            .count();
        if no_tel_count > 0 {
            limitations.push(format!(
                "Dataset contains {no_tel_count} declared dependency edge(s) with no matching telemetry observations."
            ));
        }
        limitations.extend(summarize_scenario_telemetry(
            wb,
            &raw_exposures,
            &telemetry_ev,
        ));

        let summary = Ps04AnalyzeSummary {
            total_exposed: direct_count + indirect_count,
            direct_count,
            indirect_count,
            max_hops,
            high_risk_count,
            degraded_risk_count,
            uncertain_risk_count,
        };

        Ok(Response::new(AnalyzePs04ChangeResponse {
            change: Some(selected_change),
            root_component: Some(component_to_proto(root_comp)),
            summary: Some(summary),
            exposures,
            critical_path,
            rules: wb.rules.iter().map(rule_to_proto).collect(),
            limitations,
        }))
    }
}

fn resolve_change_request(
    wb: &WorkbookData,
    req: &AnalyzePs04ChangeRequest,
) -> Result<(Ps04Change, String, ChangeType), Status> {
    let cid = req.change_id.trim();
    if !cid.is_empty() {
        let ch = wb
            .changes
            .iter()
            .find(|c| c.change_id == cid)
            .ok_or_else(|| Status::not_found(format!("unknown PS-04 change_id '{cid}'")))?;
        let ct = ch.change_type.ok_or_else(|| {
            Status::failed_precondition(format!("change '{cid}' has no change_type"))
        })?;
        return Ok((change_to_proto(ch), ch.component_id.clone(), ct));
    }

    let comp_id = req.component_id.trim();
    if comp_id.is_empty() {
        return Err(Status::invalid_argument(
            "either change_id or component_id must be provided",
        ));
    }
    let ct = parse_change_type(&req.change_type)?;
    let synthetic = Ps04Change {
        change_id: "AD_HOC".to_string(),
        component_id: comp_id.to_string(),
        change_type: change_type_label(ct).to_string(),
        description: format!("Ad-hoc {} simulation on {}", change_type_label(ct), comp_id),
        urgency: "Ad-hoc".to_string(),
    };
    Ok((synthetic, comp_id.to_string(), ct))
}

fn parse_change_type(raw: &str) -> Result<ChangeType, Status> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "unavailable" => Ok(ChangeType::Unavailable),
        "api incompatible" | "api_incompatible" | "apiincompatible" => {
            Ok(ChangeType::ApiIncompatible)
        }
        "auth incompatible" | "auth_incompatible" | "authincompatible" => {
            Ok(ChangeType::AuthIncompatible)
        }
        "event incompatible" | "event_incompatible" | "eventincompatible" => {
            Ok(ChangeType::EventIncompatible)
        }
        "schema incompatible" | "schema_incompatible" | "schemaincompatible" => {
            Ok(ChangeType::SchemaIncompatible)
        }
        _ => Err(Status::invalid_argument(format!(
            "unsupported PS-04 change_type '{raw}'"
        ))),
    }
}

fn change_type_label(ct: ChangeType) -> &'static str {
    match ct {
        ChangeType::Unavailable => "Unavailable",
        ChangeType::ApiIncompatible => "API incompatible",
        ChangeType::AuthIncompatible => "Auth incompatible",
        ChangeType::EventIncompatible => "Event incompatible",
        ChangeType::SchemaIncompatible => "Schema incompatible",
    }
}

fn component_to_proto(c: &Component) -> Ps04Component {
    Ps04Component {
        component_id: c.component_id.clone(),
        name: c.name.clone().unwrap_or_default(),
        domain: c.domain.clone().unwrap_or_default(),
        component_type: c.component_type.clone().unwrap_or_default(),
        criticality: c.criticality.clone().unwrap_or_default(),
        version: c.version.clone().unwrap_or_default(),
        owner: c.owner.clone().unwrap_or_default(),
    }
}

fn dependency_to_proto(d: &Dependency) -> Ps04Dependency {
    Ps04Dependency {
        edge_id: d.edge_id.clone(),
        consumer_id: d.consumer_id.clone(),
        provider_id: d.provider_id.clone(),
        contract_type: match d.contract_type {
            Some(ContractType::Api) => "API".to_string(),
            Some(ContractType::Event) => "Event".to_string(),
            Some(ContractType::Auth) => "Auth".to_string(),
            Some(ContractType::Data) => "Data".to_string(),
            None => String::new(),
        },
        strength: match d.strength {
            Strength::Hard => "Hard".to_string(),
            Strength::Soft => "Soft".to_string(),
            Strength::Unknown => "Unknown".to_string(),
        },
        evidence: match d.evidence {
            Some(Evidence::Confirmed) => "Confirmed".to_string(),
            Some(Evidence::Observed) => "Observed".to_string(),
            Some(Evidence::Inferred) => "Inferred".to_string(),
            None => String::new(),
        },
    }
}

fn change_to_proto(c: &Change) -> Ps04Change {
    Ps04Change {
        change_id: c.change_id.clone(),
        component_id: c.component_id.clone(),
        change_type: c
            .change_type
            .map(change_type_label)
            .unwrap_or_default()
            .to_string(),
        description: c.description.clone().unwrap_or_default(),
        urgency: c.urgency.clone().unwrap_or_default(),
    }
}

fn summarize_scenario_telemetry(
    wb: &WorkbookData,
    raw_exposures: &[Exposure],
    telemetry_ev: &TelemetryEvidence<'_>,
) -> Vec<String> {
    let path_edges: BTreeSet<&str> = raw_exposures
        .iter()
        .flat_map(|e| e.path.iter().map(String::as_str))
        .collect();
    if path_edges.is_empty() {
        return Vec::new();
    }

    let obs_by_row: HashMap<usize, &Observation> =
        wb.telemetry.iter().map(|o| (o.source_row, o)).collect();

    let mut covered_edges = 0usize;
    let mut matched_rows: BTreeSet<usize> = BTreeSet::new();
    for edge_id in &path_edges {
        if let Some(edge_tel) = telemetry_ev.for_edge(edge_id) {
            covered_edges += 1;
            for &row in &edge_tel.source_rows {
                matched_rows.insert(row);
            }
        }
    }

    let total_edges = path_edges.len();
    let missing_edges = total_edges - covered_edges;
    let obs_count = matched_rows.len();

    let mut out = vec![format!(
        "Telemetry coverage on analyzed paths: {covered_edges}/{total_edges} unique edge(s) corroborated by {obs_count} observation(s); {missing_edges} edge(s) have no matching telemetry."
    )];

    if obs_count == 0 {
        return out;
    }

    let mut total_calls: u64 = 0;
    let mut calls_present = 0usize;
    let mut status_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut min_latency: Option<u32> = None;
    let mut max_latency: Option<u32> = None;
    let mut incomplete_rows = 0usize;

    for row in matched_rows {
        if let Some(obs) = obs_by_row.get(&row) {
            if obs.timestamp.is_none()
                || obs.calls.is_none()
                || obs.status.is_none()
                || obs.latency_ms.is_none()
            {
                incomplete_rows += 1;
            }
            if let Some(c) = obs.calls {
                total_calls += u64::from(c);
                calls_present += 1;
            }
            if let Some(s) = obs.status.as_deref() {
                *status_counts.entry(s).or_insert(0) += 1;
            }
            if let Some(lat) = obs.latency_ms {
                min_latency = Some(min_latency.map_or(lat, |m| m.min(lat)));
                max_latency = Some(max_latency.map_or(lat, |m| m.max(lat)));
            }
        }
    }

    let mut parts = Vec::new();
    if calls_present > 0 {
        parts.push(format!("{total_calls} total calls"));
    }
    if !status_counts.is_empty() {
        let statuses: Vec<String> = status_counts
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        parts.push(format!("status counts [{}]", statuses.join(", ")));
    }
    if let (Some(min_l), Some(max_l)) = (min_latency, max_latency) {
        parts.push(format!("latency {min_l}–{max_l} ms"));
    }
    if !parts.is_empty() {
        out.push(format!(
            "Observed path telemetry (simulated dataset, not outage probability): {}.",
            parts.join("; ")
        ));
    }
    if incomplete_rows > 0 {
        out.push(format!(
            "Path telemetry quality: {incomplete_rows} observation(s) on analyzed paths have blank timestamp, calls, status, or latency_ms fields."
        ));
    }

    out
}

fn rule_to_proto(r: &wb_core_engine::ps04::Rule) -> Ps04Rule {
    Ps04Rule {
        rule: r.rule.clone(),
        description: r.description.clone().unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wb_core_engine::ps04::{Observation, Rule};

    fn sample_workbook() -> WorkbookData {
        WorkbookData {
            components: vec![
                Component {
                    component_id: "S001".into(),
                    name: Some("Auth Core".into()),
                    domain: Some("Identity".into()),
                    component_type: Some("Service".into()),
                    criticality: Some("Tier-1".into()),
                    version: Some("1.0".into()),
                    owner: Some("team-id".into()),
                },
                Component {
                    component_id: "S002".into(),
                    name: Some("Checkout".into()),
                    domain: Some("Commerce".into()),
                    component_type: Some("Service".into()),
                    criticality: Some("Tier-1".into()),
                    version: Some("2.0".into()),
                    owner: Some("team-com".into()),
                },
                Component {
                    component_id: "S003".into(),
                    name: Some("Web Frontend".into()),
                    domain: Some("Platform".into()),
                    component_type: Some("UI".into()),
                    criticality: Some("Tier-2".into()),
                    version: Some("3.0".into()),
                    owner: Some("team-ui".into()),
                },
                Component {
                    component_id: "S004".into(),
                    name: Some("Isolated Job".into()),
                    domain: Some("Analytics".into()),
                    component_type: Some("Worker".into()),
                    criticality: None,
                    version: None,
                    owner: None,
                },
            ],
            dependencies: vec![
                Dependency {
                    edge_id: "L001".into(),
                    consumer_id: "S002".into(),
                    provider_id: "S001".into(),
                    contract_type: Some(ContractType::Auth),
                    strength: Strength::Hard,
                    evidence: Some(Evidence::Confirmed),
                },
                Dependency {
                    edge_id: "L002".into(),
                    consumer_id: "S003".into(),
                    provider_id: "S002".into(),
                    contract_type: Some(ContractType::Api),
                    strength: Strength::Unknown,
                    evidence: Some(Evidence::Inferred),
                },
            ],
            telemetry: vec![Observation {
                observation_id: "O1".into(),
                edge_id: Some("L001".into()),
                source_row: 2,
                timestamp: Some("2026-11-01 10:00:00".into()),
                consumer_id: "S002".into(),
                provider_id: "S001".into(),
                calls: Some(120),
                status: Some("OK".into()),
                latency_ms: Some(12),
            }],
            changes: vec![
                Change {
                    change_id: "CH001".into(),
                    component_id: "S001".into(),
                    change_type: Some(ChangeType::AuthIncompatible),
                    description: Some("Rotate JWT signing key".into()),
                    urgency: Some("High".into()),
                },
                Change {
                    change_id: "CH002".into(),
                    component_id: "S001".into(),
                    change_type: Some(ChangeType::ApiIncompatible),
                    description: Some("Contract mismatch test".into()),
                    urgency: Some("Low".into()),
                },
                Change {
                    change_id: "CH003".into(),
                    component_id: "S004".into(),
                    change_type: Some(ChangeType::Unavailable),
                    description: Some("Zero impact test".into()),
                    urgency: Some("Low".into()),
                },
            ],
            rules: vec![Rule {
                rule: "R1".into(),
                description: Some("Provider to consumer".into()),
            }],
        }
    }

    #[tokio::test]
    async fn test_get_dataset_and_multihop_analysis() {
        let svc = Ps04ServiceImpl::from_workbook("mem://test.xlsx", sample_workbook());

        let ds = svc
            .get_dataset(Request::new(GetPs04DatasetRequest {}))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(ds.summary.as_ref().unwrap().component_count, 4);
        assert_eq!(ds.summary.as_ref().unwrap().dependency_count, 2);
        assert_eq!(ds.summary.as_ref().unwrap().change_count, 3);

        // CH001: AuthIncompatible on S001 -> S002 (direct High) -> S003 (indirect Uncertain)
        let res = svc
            .analyze_change(Request::new(AnalyzePs04ChangeRequest {
                change_id: "CH001".into(),
                component_id: String::new(),
                change_type: String::new(),
            }))
            .await
            .unwrap()
            .into_inner();

        let sum = res.summary.unwrap();
        assert_eq!(sum.total_exposed, 2);
        assert_eq!(sum.direct_count, 1);
        assert_eq!(sum.indirect_count, 1);
        assert_eq!(sum.max_hops, 2);
        assert_eq!(sum.high_risk_count, 1);
        assert_eq!(sum.uncertain_risk_count, 1);
        assert_eq!(res.exposures.len(), 3); // root + 2 dependents
        assert_eq!(
            res.exposures[1].path_edges[0]
                .telemetry
                .as_ref()
                .unwrap()
                .observation_count,
            1
        );
        assert!(res.critical_path.is_some());
    }

    #[tokio::test]
    async fn test_contract_mismatch_and_zero_impact() {
        let svc = Ps04ServiceImpl::from_workbook("mem://test.xlsx", sample_workbook());

        // CH002: ApiIncompatible on S001 (only Auth edge L001) -> 0 dependents
        let mismatch = svc
            .analyze_change(Request::new(AnalyzePs04ChangeRequest {
                change_id: "CH002".into(),
                component_id: String::new(),
                change_type: String::new(),
            }))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(mismatch.summary.as_ref().unwrap().total_exposed, 0);
        assert_eq!(mismatch.exposures.len(), 1); // root only

        // CH003: Isolated S004 -> 0 dependents
        let zero = svc
            .analyze_change(Request::new(AnalyzePs04ChangeRequest {
                change_id: "CH003".into(),
                component_id: String::new(),
                change_type: String::new(),
            }))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(zero.summary.as_ref().unwrap().total_exposed, 0);
    }

    #[tokio::test]
    async fn test_error_handling_missing_workbook_and_invalid_inputs() {
        let missing_svc = Ps04ServiceImpl::from_path("nonexistent/missing.xlsx");
        let err = missing_svc
            .get_dataset(Request::new(GetPs04DatasetRequest {}))
            .await
            .unwrap_err();
        assert_eq!(err.code(), tonic::Code::FailedPrecondition);

        let svc = Ps04ServiceImpl::from_workbook("mem://test.xlsx", sample_workbook());
        let not_found = svc
            .analyze_change(Request::new(AnalyzePs04ChangeRequest {
                change_id: "CH999".into(),
                component_id: String::new(),
                change_type: String::new(),
            }))
            .await
            .unwrap_err();
        assert_eq!(not_found.code(), tonic::Code::NotFound);

        let bad_type = svc
            .analyze_change(Request::new(AnalyzePs04ChangeRequest {
                change_id: String::new(),
                component_id: "S001".into(),
                change_type: "Reboot".into(),
            }))
            .await
            .unwrap_err();
        assert_eq!(bad_type.code(), tonic::Code::InvalidArgument);
    }

    #[tokio::test]
    async fn test_telemetry_coverage_and_metrics_on_analyzed_paths() {
        let svc = Ps04ServiceImpl::from_workbook("mem://test.xlsx", sample_workbook());
        let res = svc
            .analyze_change(Request::new(AnalyzePs04ChangeRequest {
                change_id: "CH001".into(),
                component_id: String::new(),
                change_type: String::new(),
            }))
            .await
            .unwrap()
            .into_inner();

        assert!(
            res.limitations.iter().any(|l| l.contains(
                "Telemetry coverage on analyzed paths: 1/2 unique edge(s) corroborated by 1 observation(s); 1 edge(s) have no matching telemetry."
            )),
            "limitations were: {:?}",
            res.limitations
        );
        assert!(
            res.limitations.iter().any(|l| l.contains(
                "Observed path telemetry (simulated dataset, not outage probability): 120 total calls; status counts [OK=1]; latency 12–12 ms."
            )),
            "limitations were: {:?}",
            res.limitations
        );
    }

    #[tokio::test]
    async fn test_telemetry_missing_fields_and_zero_exposure() {
        let mut wb = sample_workbook();
        wb.telemetry.push(Observation {
            observation_id: "O2".into(),
            edge_id: Some("L001".into()),
            source_row: 3,
            timestamp: None,
            consumer_id: "S002".into(),
            provider_id: "S001".into(),
            calls: None,
            status: Some("Timeout".into()),
            latency_ms: None,
        });
        let svc = Ps04ServiceImpl::from_workbook("mem://test.xlsx", wb);

        let res = svc
            .analyze_change(Request::new(AnalyzePs04ChangeRequest {
                change_id: "CH001".into(),
                component_id: String::new(),
                change_type: String::new(),
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(res
            .limitations
            .iter()
            .any(|l| l.contains("status counts [OK=1, Timeout=1]")));
        assert!(res
            .limitations
            .iter()
            .any(|l| l.contains("Path telemetry quality: 1 observation(s)")));

        // Zero-exposure scenario should not emit path-telemetry coverage
        let zero = svc
            .analyze_change(Request::new(AnalyzePs04ChangeRequest {
                change_id: "CH003".into(),
                component_id: String::new(),
                change_type: String::new(),
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(!zero
            .limitations
            .iter()
            .any(|l| l.contains("Telemetry coverage on analyzed paths")));
    }

    #[tokio::test]
    async fn test_import_workbook_validation_atomicity_and_reset() {
        let svc = Ps04ServiceImpl::from_workbook("mem://default.xlsx", sample_workbook());

        // 1. Invalid / corrupted workbook must fail and preserve default active dataset
        let err = svc
            .import_workbook(Request::new(ImportPs04WorkbookRequest {
                filename: "broken.xlsx".into(),
                content: b"not-a-valid-xlsx".to_vec(),
            }))
            .await
            .unwrap_err();
        assert_eq!(err.code(), tonic::Code::InvalidArgument);

        let ds_after_fail = svc
            .get_dataset(Request::new(GetPs04DatasetRequest {}))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(ds_after_fail.workbook_path, "mem://default.xlsx");
        assert_eq!(ds_after_fail.summary.unwrap().component_count, 4);

        // 2. Valid workbook import swaps active dataset & updates simulation
        let candidate = ["data/PS04_Before_It_Breaks.xlsx", "../data/PS04_Before_It_Breaks.xlsx"]
            .iter()
            .map(Path::new)
            .find(|p| p.exists())
            .expect("bundled PS04 workbook must exist for test");
        let bytes = std::fs::read(candidate).unwrap();

        let imported = svc
            .import_workbook(Request::new(ImportPs04WorkbookRequest {
                filename: "custom_sim.xlsx".into(),
                content: bytes,
            }))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(imported.workbook_path, "custom_sim.xlsx");
        assert!(imported.is_custom);
        assert_eq!(imported.summary.unwrap().component_count, 60);

        let ds_active = svc
            .get_dataset(Request::new(GetPs04DatasetRequest {}))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(ds_active.workbook_path, "custom_sim.xlsx");
        assert!(ds_active.is_custom);

        // 2b. Importing a custom workbook with the default filename still marks is_custom = true
        let same_name = svc
            .import_workbook(Request::new(ImportPs04WorkbookRequest {
                filename: "PS04_Before_It_Breaks.xlsx".into(),
                content: std::fs::read(candidate).unwrap(),
            }))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(same_name.workbook_path, "PS04_Before_It_Breaks.xlsx");
        assert!(same_name.is_custom);

        // 3. Reset restores default dataset
        let reset = svc
            .reset_workbook(Request::new(ResetPs04WorkbookRequest {}))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(reset.workbook_path, "mem://default.xlsx");
        assert!(!reset.is_custom);
        assert_eq!(reset.summary.unwrap().component_count, 4);
    }
}

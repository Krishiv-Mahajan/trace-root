//! Data-quality warnings for a successfully imported PS-04 workbook.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::telemetry::{DependencyLookup, LinkIssue};
use super::{Dependency, Strength, WorkbookData};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningKind {
    MissingValue,
    UnknownStrength,
    ConflictingStrength,
    UnknownComponent,
    UnknownEdge,
    EdgeEndpointMismatch,
    AmbiguousDependency,
    UndeclaredDependency,
    NoTelemetry,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct DataQualityWarning<'a> {
    pub kind: WarningKind,
    pub sheet: &'static str,
    pub record_id: &'a str,
    pub source_row: Option<usize>,
    pub message: String,
}

impl WorkbookData {
    /// Report gaps and conflicts without changing declared edges or telemetry.
    pub fn data_quality_warnings(&self) -> Vec<DataQualityWarning<'_>> {
        use WarningKind::*;

        let mut warnings = Vec::new();
        let mut report = |kind, sheet, record_id, source_row, message| {
            warnings.push(DataQualityWarning {
                kind,
                sheet,
                record_id,
                source_row,
                message,
            });
        };
        let components: HashSet<_> = self
            .components
            .iter()
            .map(|c| c.component_id.as_str())
            .collect();
        let mut observed = HashSet::new();
        let lookup = DependencyLookup::new(&self.dependencies);
        for row in &self.telemetry {
            let mut warn = |kind, message| {
                report(
                    kind,
                    "Telemetry",
                    row.observation_id.as_str(),
                    Some(row.source_row),
                    message,
                )
            };
            for (column, missing) in [
                ("timestamp", row.timestamp.is_none()),
                ("calls", row.calls.is_none()),
                ("status", row.status.is_none()),
                ("latency_ms", row.latency_ms.is_none()),
            ] {
                if missing {
                    warn(MissingValue, format!("{column} is blank"));
                }
            }
            let mut unknown_endpoint = false;
            for (column, id) in [
                ("consumer_id", &row.consumer_id),
                ("provider_id", &row.provider_id),
            ] {
                if !components.contains(id.as_str()) {
                    unknown_endpoint = true;
                    warn(
                        UnknownComponent,
                        format!("{column} {id:?} is absent from Components"),
                    );
                }
            }
            if unknown_endpoint {
                continue;
            }
            match lookup.resolve(row) {
                Ok(edge_id) => {
                    observed.insert(edge_id);
                }
                Err(LinkIssue::UnknownEdge) => warn(
                    UnknownEdge,
                    format!(
                        "edge_id {:?} is absent from Dependencies",
                        row.edge_id.as_deref().unwrap_or_default()
                    ),
                ),
                Err(LinkIssue::EndpointMismatch) => warn(
                    EdgeEndpointMismatch,
                    format!(
                        "edge_id {:?} has different endpoints in Dependencies",
                        row.edge_id.as_deref().unwrap_or_default()
                    ),
                ),
                Err(LinkIssue::AmbiguousPair) => warn(
                    AmbiguousDependency,
                    format!(
                        "Multiple declared edges link {} to {}. An edge ID is needed.",
                        row.consumer_id, row.provider_id
                    ),
                ),
                Err(LinkIssue::UndeclaredPair) => warn(
                    UndeclaredDependency,
                    format!(
                        "No declared edge links {} to {}",
                        row.consumer_id, row.provider_id
                    ),
                ),
            }
        }

        let mut known_strengths = HashMap::<_, &Dependency>::new();
        for edge in &self.dependencies {
            let mut warn =
                |kind, message| report(kind, "Dependencies", edge.edge_id.as_str(), None, message);
            if edge.contract_type.is_none() {
                warn(MissingValue, "contract_type is blank".into());
            }
            if edge.evidence.is_none() {
                warn(MissingValue, "evidence is blank".into());
            }
            if edge.strength == Strength::Unknown {
                warn(UnknownStrength, "Dependency strength is unknown".into());
            } else {
                let key = (
                    edge.consumer_id.as_str(),
                    edge.provider_id.as_str(),
                    edge.contract_type,
                );
                let other = known_strengths.entry(key).or_insert(edge);
                if other.strength != edge.strength {
                    warn(
                        ConflictingStrength,
                        format!(
                            "Strength conflicts with {} for the same endpoints and contract",
                            other.edge_id
                        ),
                    );
                }
            }
            if !observed.contains(edge.edge_id.as_str()) {
                warn(
                    NoTelemetry,
                    "No telemetry observation matched this edge".into(),
                );
            }
        }

        for change in &self.changes {
            if change.change_type.is_none() {
                report(
                    MissingValue,
                    "Changes",
                    change.change_id.as_str(),
                    None,
                    "change_type is blank".into(),
                );
            }
        }
        warnings
    }
}

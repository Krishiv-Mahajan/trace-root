//! Telemetry provenance for declared dependencies and selected impact paths.

use std::collections::HashMap;

use serde::Serialize;

use super::{Dependency, Exposure, Observation};

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct EdgeTelemetry<'a> {
    pub edge_id: &'a str,
    pub observation_count: usize,
    pub first_timestamp: Option<&'a str>,
    pub last_timestamp: Option<&'a str>,
    /// One-based row numbers in the Telemetry worksheet.
    pub source_rows: Vec<usize>,
}

#[derive(Debug)]
pub struct TelemetryEvidence<'a> {
    by_edge: HashMap<&'a str, EdgeTelemetry<'a>>,
    unmatched: Vec<&'a Observation>,
}

impl<'a> TelemetryEvidence<'a> {
    /// Match observations to declared edges. A directional pair must identify a single edge.
    /// An explicit edge ID with conflicting endpoints stays unmatched.
    pub fn new(dependencies: &'a [Dependency], observations: &'a [Observation]) -> Self {
        let mut by_id = HashMap::new();
        let mut by_pair = HashMap::new();
        for edge in dependencies {
            let pair = (edge.consumer_id.as_str(), edge.provider_id.as_str());
            by_id.insert(edge.edge_id.as_str(), pair);
            by_pair
                .entry(pair)
                .and_modify(|edge| *edge = None)
                .or_insert(Some(edge.edge_id.as_str()));
        }

        let mut by_edge = HashMap::new();
        let mut unmatched = Vec::new();
        for observation in observations {
            let pair = (
                observation.consumer_id.as_str(),
                observation.provider_id.as_str(),
            );
            let edge = match observation.edge_id.as_deref() {
                Some(id) => by_id
                    .get_key_value(id)
                    .filter(|(_, endpoints)| **endpoints == pair)
                    .map(|(&id, _)| id),
                None => by_pair.get(&pair).copied().flatten(),
            };
            let Some(edge_id) = edge else {
                unmatched.push(observation);
                continue;
            };

            let evidence = by_edge.entry(edge_id).or_insert(EdgeTelemetry {
                edge_id,
                observation_count: 0,
                first_timestamp: None,
                last_timestamp: None,
                source_rows: Vec::new(),
            });
            evidence.observation_count += 1;
            evidence.source_rows.push(observation.source_row);
            if let Some(timestamp) = observation.timestamp.as_deref() {
                // The sheet uses sortable ISO local timestamps.
                evidence.first_timestamp = Some(
                    evidence
                        .first_timestamp
                        .map_or(timestamp, |first| first.min(timestamp)),
                );
                evidence.last_timestamp = Some(
                    evidence
                        .last_timestamp
                        .map_or(timestamp, |last| last.max(timestamp)),
                );
            }
        }

        Self { by_edge, unmatched }
    }

    pub fn for_edge(&self, edge_id: &str) -> Option<&EdgeTelemetry<'a>> {
        self.by_edge.get(edge_id)
    }

    pub fn unmatched(&self) -> &[&'a Observation] {
        &self.unmatched
    }

    /// Add only the telemetry found on the selected path, in path order.
    pub fn with_telemetry<'result>(
        &'result self,
        result: &'result Exposure,
    ) -> ExposureWithTelemetry<'result> {
        ExposureWithTelemetry {
            result,
            telemetry: result
                .path
                .iter()
                .filter_map(|edge_id| self.for_edge(edge_id))
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ExposureWithTelemetry<'a> {
    #[serde(flatten)]
    result: &'a Exposure,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    telemetry: Vec<&'a EdgeTelemetry<'a>>,
}

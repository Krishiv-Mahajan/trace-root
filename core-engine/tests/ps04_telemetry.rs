#![cfg(feature = "ps04-xlsx")]

use std::path::Path;

use wb_core_engine::ps04::telemetry::TelemetryEvidence;
use wb_core_engine::ps04::{
    load_workbook, ChangeType, ContractType, Dependency, Evidence, ImpactGraph, Observation,
    Strength,
};

fn edge(id: &str) -> Dependency {
    Dependency {
        edge_id: id.into(),
        consumer_id: "consumer".into(),
        provider_id: "provider".into(),
        contract_type: Some(ContractType::Api),
        strength: Strength::Hard,
        evidence: Some(Evidence::Confirmed),
    }
}

fn observation(row: usize, timestamp: &str) -> Observation {
    Observation {
        observation_id: format!("O{row}"),
        edge_id: None,
        source_row: row,
        timestamp: Some(timestamp.into()),
        consumer_id: "consumer".into(),
        provider_id: "provider".into(),
        calls: Some(10),
        status: Some("OK".into()),
        latency_ms: Some(5),
    }
}

#[test]
fn matches_declared_edge_and_keeps_duplicate_payload_rows() {
    let edges = [edge("L1")];
    let observations = [
        observation(2, "2026-10-02 10:00:00"),
        observation(3, "2026-10-01 12:00:00"),
        observation(4, "2026-10-01 12:00:00"),
    ];
    let evidence = TelemetryEvidence::new(&edges, &observations);
    let summary = evidence.for_edge("L1").unwrap();
    assert_eq!(summary.observation_count, 3);
    assert_eq!(summary.source_rows, [2, 3, 4]);
    assert_eq!(summary.first_timestamp, Some("2026-10-01 12:00:00"));
    assert_eq!(summary.last_timestamp, Some("2026-10-02 10:00:00"));
    assert!(evidence.unmatched().is_empty());
}

#[test]
fn explicit_ids_disambiguate_and_unmatched_rows_are_retained() {
    let edges = [edge("L1"), edge("L2")];
    let observations = [
        Observation {
            edge_id: Some("L2".into()),
            ..observation(2, "2026-10-01 12:00:00")
        },
        observation(3, "2026-10-01 12:00:00"),
        Observation {
            provider_id: "unknown".into(),
            ..observation(4, "2026-10-01 12:00:00")
        },
        Observation {
            edge_id: Some("missing".into()),
            ..observation(5, "2026-10-01 12:00:00")
        },
        Observation {
            edge_id: Some("L1".into()),
            consumer_id: "wrong".into(),
            ..observation(6, "2026-10-01 12:00:00")
        },
    ];
    let evidence = TelemetryEvidence::new(&edges, &observations);
    assert_eq!(evidence.for_edge("L2").unwrap().source_rows, [2]);
    assert!(evidence.for_edge("L1").is_none());
    assert_eq!(
        evidence.unmatched(),
        [
            &observations[1],
            &observations[2],
            &observations[3],
            &observations[4]
        ]
    );
}

#[test]
fn empty_telemetry_preserves_existing_json() {
    let edges = [edge("L1")];
    let graph = ImpactGraph::new(["provider", "consumer"], &edges);
    let results = graph.analyze("provider", ChangeType::Unavailable).unwrap();
    let evidence = TelemetryEvidence::new(&edges, &[]);
    assert!(evidence.for_edge("L1").is_none());
    assert!(evidence.unmatched().is_empty());
    for result in &results {
        assert_eq!(
            serde_json::to_string_pretty(&evidence.with_telemetry(result)).unwrap(),
            serde_json::to_string_pretty(result).unwrap()
        );
    }
}

#[test]
#[ignore = "requires the local participant workbook in data/"]
fn workbook_telemetry_reconciles_and_enriches_only_edges_on_each_selected_path() {
    let workbook = load_workbook(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/PS04_Before_It_Breaks.xlsx"),
    )
    .unwrap();
    let evidence = TelemetryEvidence::new(&workbook.dependencies, &workbook.telemetry);
    assert!(evidence.unmatched().is_empty());
    let summaries = workbook
        .dependencies
        .iter()
        .filter_map(|edge| evidence.for_edge(&edge.edge_id))
        .collect::<Vec<_>>();
    assert_eq!(summaries.len(), 105);
    let mut rows = summaries
        .iter()
        .flat_map(|summary| summary.source_rows.iter().copied())
        .collect::<Vec<_>>();
    rows.sort_unstable();
    assert_eq!(rows, (2..=601).collect::<Vec<_>>());

    let graph = ImpactGraph::new(
        workbook.components.iter().map(|c| c.component_id.as_str()),
        &workbook.dependencies,
    );
    let mut result_count = 0;
    let mut with_evidence = 0;
    for change in &workbook.changes {
        let results = graph
            .analyze(&change.component_id, change.change_type.unwrap())
            .unwrap();
        result_count += results.len();
        for result in results {
            let mut enriched = serde_json::to_value(evidence.with_telemetry(&result)).unwrap();
            let expected = result
                .path
                .iter()
                .filter_map(|edge| evidence.for_edge(edge))
                .collect::<Vec<_>>();
            let telemetry = enriched.as_object_mut().unwrap().remove("telemetry");
            if expected.is_empty() {
                assert!(telemetry.is_none());
            } else {
                with_evidence += 1;
                assert_eq!(telemetry.unwrap(), serde_json::to_value(expected).unwrap());
            }
            assert_eq!(enriched, serde_json::to_value(result).unwrap());
        }
    }
    assert_eq!(workbook.changes.len(), 36);
    assert_eq!(result_count, 115);
    assert!(with_evidence > 0);
}

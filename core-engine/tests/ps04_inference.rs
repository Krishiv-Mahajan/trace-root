#![cfg(feature = "ps04-xlsx")]

use std::path::Path;

use wb_core_engine::ps04::{
    load_workbook, Component, ContractType, Dependency, Evidence, Observation, Strength,
    WorkbookData,
};

#[test]
fn infers_only_supported_undeclared_pairs_and_preserves_source_rows() {
    let workbook = WorkbookData {
        components: ["A", "B", "C"]
            .into_iter()
            .map(|id| Component {
                component_id: id.into(),
                name: None,
                domain: None,
                component_type: None,
                criticality: None,
                version: None,
                owner: None,
            })
            .collect(),
        dependencies: [("L1", ContractType::Api), ("L2", ContractType::Data)]
            .into_iter()
            .map(|(id, contract)| Dependency {
                edge_id: id.into(),
                consumer_id: "A".into(),
                provider_id: "B".into(),
                contract_type: Some(contract),
                strength: Strength::Hard,
                evidence: Some(Evidence::Confirmed),
            })
            .collect(),
        telemetry: [
            (9, "B", "A", "OK", 1, None),
            (2, "B", "A", "OK", 2, None),
            (3, "A", "B", "OK", 1, None),
            (4, "A", "B", "OK", 1, Some("L2")),
            (5, "C", "A", "Timeout", 1, None),
            (6, "C", "B", "OK", 1, Some("missing")),
            (7, "B", "missing", "OK", 1, None),
            (8, "C", "C", "OK", 1, None),
            (10, "A", "C", "OK", 0, None),
            (11, "B", "C", "OK", 1, Some("L1")),
        ]
        .into_iter()
        .map(
            |(source_row, consumer, provider, status, calls, edge)| Observation {
                observation_id: format!("O{source_row}"),
                edge_id: edge.map(str::to_owned),
                source_row,
                timestamp: None,
                consumer_id: consumer.into(),
                provider_id: provider.into(),
                calls: Some(calls),
                status: Some(status.into()),
                latency_ms: None,
            },
        )
        .collect(),
        changes: Vec::new(),
        rules: Vec::new(),
    };

    let candidates = workbook.inferred_links();
    assert_eq!(workbook.dependencies.len(), 2);
    assert_eq!(candidates.len(), 1);
    let candidate = &candidates[0];
    assert_eq!((candidate.consumer_id, candidate.provider_id), ("B", "A"));
    assert_eq!(candidate.evidence, Evidence::Inferred);
    assert_eq!(candidate.strength, Strength::Unknown);
    assert_eq!(candidate.contract_type, None);
    assert_eq!(
        candidate
            .observations
            .iter()
            .map(|row| row.source_row)
            .collect::<Vec<_>>(),
        [2, 9]
    );
}

#[test]
#[ignore = "requires the local participant workbook in data/"]
fn workbook_has_no_supported_undeclared_pairs() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/PS04_Before_It_Breaks.xlsx");
    let workbook = load_workbook(path).unwrap();
    assert_eq!(workbook.telemetry.len(), 600);
    assert!(workbook.inferred_links().is_empty());
}

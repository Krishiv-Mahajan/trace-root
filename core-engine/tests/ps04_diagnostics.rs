#![cfg(feature = "ps04-xlsx")]

use std::path::Path;

use wb_core_engine::ps04::diagnostics::WarningKind;
use wb_core_engine::ps04::{
    load_workbook, Component, ContractType, Dependency, Evidence, Observation, Strength,
    WorkbookData,
};

fn component(id: &str) -> Component {
    Component {
        component_id: id.into(),
        name: None,
        domain: None,
        component_type: None,
        criticality: None,
        version: None,
        owner: None,
    }
}

fn edge(id: &str, strength: Strength) -> Dependency {
    Dependency {
        edge_id: id.into(),
        consumer_id: "C".into(),
        provider_id: "P".into(),
        contract_type: Some(ContractType::Api),
        strength,
        evidence: Some(Evidence::Confirmed),
    }
}

#[test]
fn reports_missing_values_conflicts_and_unresolved_telemetry() {
    let workbook = WorkbookData {
        components: ["C", "P"].into_iter().map(component).collect(),
        dependencies: vec![edge("L1", Strength::Hard), edge("L2", Strength::Soft)],
        telemetry: [
            ("O1", "C", "P", None),
            ("O2", "C", "missing", None),
            ("O3", "C", "P", Some("missing")),
            ("O4", "P", "C", Some("L1")),
            ("O5", "P", "C", None),
            ("O6", "C", "P", Some("L2")),
        ]
        .into_iter()
        .enumerate()
        .map(|(offset, (id, consumer, provider, edge))| Observation {
            observation_id: id.into(),
            edge_id: edge.map(str::to_owned),
            source_row: offset + 2,
            timestamp: None,
            consumer_id: consumer.into(),
            provider_id: provider.into(),
            calls: Some(1),
            status: Some("OK".into()),
            latency_ms: Some(1),
        })
        .collect(),
        changes: Vec::new(),
        rules: Vec::new(),
    };
    let warnings = workbook.data_quality_warnings();
    for (id, kind, row) in [
        ("O1", WarningKind::MissingValue, Some(2)),
        ("O1", WarningKind::AmbiguousDependency, Some(2)),
        ("O2", WarningKind::UnknownComponent, Some(3)),
        ("O3", WarningKind::UnknownEdge, Some(4)),
        ("O4", WarningKind::EdgeEndpointMismatch, Some(5)),
        ("O5", WarningKind::UndeclaredDependency, Some(6)),
        ("L2", WarningKind::ConflictingStrength, None),
        ("L1", WarningKind::NoTelemetry, None),
    ] {
        assert!(
            warnings.iter().any(|warning| {
                warning.record_id == id && warning.kind == kind && warning.source_row == row
            }),
            "missing {kind:?} for {id}"
        );
    }
    assert!(!warnings
        .iter()
        .any(|warning| warning.record_id == "L2" && warning.kind == WarningKind::NoTelemetry));
}

#[test]
#[ignore = "requires the local participant workbook in data/"]
fn workbook_warnings_include_the_declared_edges_without_telemetry() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/PS04_Before_It_Breaks.xlsx");
    let workbook = load_workbook(path).unwrap();
    let warnings = workbook.data_quality_warnings();
    let uncovered: Vec<_> = warnings
        .iter()
        .filter(|warning| warning.kind == WarningKind::NoTelemetry)
        .map(|warning| warning.record_id)
        .collect();
    assert_eq!(uncovered, ["L010", "L099"]);
    assert!(warnings.iter().all(|warning| warning.sheet != "Telemetry"));
    println!(
        "{} warnings: {} edges without telemetry, {} with unknown strength",
        warnings.len(),
        uncovered.len(),
        warnings
            .iter()
            .filter(|warning| warning.kind == WarningKind::UnknownStrength)
            .count()
    );
}

#![cfg(feature = "ps04-xlsx")]

use std::path::Path;

use wb_core_engine::ps04::{load_workbook, ChangeType, ContractType, Evidence, Strength};

#[test]
fn schema_incompatible_matches_only_data_on_the_first_hop() {
    let change = ChangeType::SchemaIncompatible;
    assert!(change.matches_first_hop(Some(ContractType::Data)));
    for contract in [ContractType::Api, ContractType::Auth, ContractType::Event] {
        assert!(!change.matches_first_hop(Some(contract)));
    }
    assert!(!change.matches_first_hop(None));
}

#[test]
#[ignore = "requires the local participant workbook in data/"]
fn workbook_l004_exposes_s002_when_s005_changes() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/PS04_Before_It_Breaks.xlsx");
    let data = load_workbook(path).expect("import the PS-04 participant workbook");
    assert_eq!(data.components.len(), 60);
    assert_eq!(data.dependencies.len(), 107);
    assert_eq!(data.telemetry.len(), 600);
    assert_eq!(data.changes.len(), 36);
    assert_eq!(
        data.rules
            .iter()
            .map(|rule| rule.rule.as_str())
            .collect::<Vec<_>>(),
        ["R1", "R2", "R3", "R4", "R5", "R6"]
    );

    let exposure = data
        .incoming_dependencies("S005")
        .filter(|edge| ChangeType::Unavailable.matches_first_hop(edge.contract_type))
        .find(|edge| edge.edge_id == "L004")
        .expect("L004 must be eligible from changed provider S005 (R1–R2)");
    assert_eq!(exposure.provider_id, "S005");
    assert_eq!(exposure.consumer_id, "S002");
    assert_eq!(exposure.contract_type, Some(ContractType::Api));
    assert_eq!(exposure.strength, Strength::Hard);
    assert_eq!(exposure.evidence, Some(Evidence::Confirmed));
    assert!(!data
        .incoming_dependencies("S002")
        .any(|edge| edge.edge_id == "L004"));
}

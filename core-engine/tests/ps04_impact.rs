#![cfg(feature = "ps04-xlsx")]

use std::path::Path;

use wb_core_engine::ps04::{
    load_workbook, ChangeType, ContractType, Dependency, Evidence, ImpactGraph, Risk, Strength,
};

fn edge(id: &str, provider: &str, consumer: &str, strength: Strength) -> Dependency {
    Dependency {
        edge_id: id.into(),
        consumer_id: consumer.into(),
        provider_id: provider.into(),
        contract_type: Some(ContractType::Api),
        strength,
        evidence: Some(Evidence::Confirmed),
    }
}

#[test]
fn cycles_and_self_loops_return_each_component_once() {
    let edges = [
        edge("E1", "root", "a", Strength::Hard),
        Dependency {
            contract_type: Some(ContractType::Data),
            ..edge("E2", "a", "b", Strength::Hard)
        },
        edge("E3", "b", "root", Strength::Hard),
        edge("E4", "a", "a", Strength::Hard),
        Dependency {
            contract_type: Some(ContractType::Auth),
            ..edge("E5", "root", "auth", Strength::Hard)
        },
    ];
    let graph = ImpactGraph::new(["root", "a", "b", "auth"], &edges);
    let results = graph.analyze("root", ChangeType::ApiIncompatible).unwrap();
    assert_eq!(
        results
            .iter()
            .map(|r| r.component_id.as_str())
            .collect::<Vec<_>>(),
        ["a", "b", "root"]
    );
    assert_eq!(results[1].path, ["E1", "E2"]);
    assert_eq!(results[2].risk, Risk::High);
    assert!(results[2].path.is_empty());
}

#[test]
fn component_without_dependents_returns_only_the_root() {
    let edges = [edge("E1", "provider", "root", Strength::Hard)];
    let graph = ImpactGraph::new(["root", "provider"], &edges);
    let results = graph.analyze("root", ChangeType::Unavailable).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].component_id, "root");
    assert_eq!(results[0].risk, Risk::High);
    assert_eq!(results[0].hops, 0);
    assert!(results[0].path.is_empty());
    assert!(graph.analyze("absent", ChangeType::Unavailable).is_err());
}

#[test]
fn stronger_paths_win_and_weak_edges_lower_path_risk() {
    let edges = [
        edge("E0", "root", "a", Strength::Soft),
        edge("E2", "root", "b", Strength::Hard),
        edge("E3", "b", "a", Strength::Hard),
        edge("E4", "a", "c", Strength::Soft),
        edge("E1", "root", "a", Strength::Soft),
        Dependency {
            evidence: Some(Evidence::Inferred),
            ..edge("E5", "c", "d", Strength::Hard)
        },
        Dependency {
            evidence: None,
            ..edge("E6", "root", "e", Strength::Hard)
        },
        edge("E7", "root", "f", Strength::Unknown),
    ];
    let graph = ImpactGraph::new(["root", "a", "b", "c", "d", "e", "f"], &edges);
    let results = graph.analyze("root", ChangeType::Unavailable).unwrap();
    let get = |id| {
        results
            .iter()
            .find(|result| result.component_id == id)
            .unwrap()
    };
    assert_eq!(get("a").risk, Risk::High);
    assert_eq!(get("a").path, ["E2", "E3"]);
    assert_eq!(get("c").risk, Risk::Degraded);
    assert_eq!(get("c").path, ["E0", "E4"]);
    assert!(get("c").reason.contains("R4–R5"));
    assert_eq!(get("d").risk, Risk::Uncertain);
    assert!(get("d").reason.contains("E5"));
    assert_eq!(get("e").risk, Risk::Uncertain);
    assert_eq!(get("f").risk, Risk::Uncertain);
}

#[test]
#[ignore = "requires the local participant workbook in data/"]
fn real_workbook_unavailable_exposes_more_first_hop_contracts_than_incompatible() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/PS04_Before_It_Breaks.xlsx");
    let data = load_workbook(path).unwrap();
    let graph = ImpactGraph::new(
        data.components.iter().map(|c| c.component_id.as_str()),
        &data.dependencies,
    );
    let case = data
        .changes
        .iter()
        .find(|change| change.change_id == "CH003")
        .unwrap();
    let unavailable = graph
        .analyze(&case.component_id, ChangeType::Unavailable)
        .unwrap();
    let incompatible = graph
        .analyze(&case.component_id, case.change_type.unwrap())
        .unwrap();
    let first_hops = |results: &[wb_core_engine::ps04::Exposure]| {
        results
            .iter()
            .filter(|r| r.hops == 1)
            .map(|r| r.path[0].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(first_hops(&unavailable), ["L003", "L007", "L102"]);
    assert_eq!(first_hops(&incompatible), ["L007"]);
    assert!(incompatible
        .iter()
        .filter(|result| result.hops > 0)
        .all(|result| result.path[0] == "L007"));
}

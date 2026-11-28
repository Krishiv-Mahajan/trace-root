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

#[test]
fn unavailable_and_incompatible_respect_blank_and_typed_first_hop_contracts() {
    let edges = [
        Dependency {
            contract_type: None,
            ..edge("E_BLANK", "root", "c_blank", Strength::Hard)
        },
        Dependency {
            contract_type: Some(ContractType::Auth),
            ..edge("E_AUTH", "root", "c_auth", Strength::Hard)
        },
        Dependency {
            contract_type: Some(ContractType::Event),
            ..edge("E_EVENT", "root", "c_event", Strength::Hard)
        },
    ];
    let graph = ImpactGraph::new(["root", "c_blank", "c_auth", "c_event"], &edges);

    let unavail: Vec<_> = graph
        .analyze("root", ChangeType::Unavailable)
        .unwrap()
        .into_iter()
        .filter(|r| r.hops > 0)
        .map(|r| r.component_id)
        .collect();
    assert_eq!(unavail, ["c_auth", "c_blank", "c_event"]);

    let auth: Vec<_> = graph
        .analyze("root", ChangeType::AuthIncompatible)
        .unwrap()
        .into_iter()
        .filter(|r| r.hops > 0)
        .map(|r| r.component_id)
        .collect();
    assert_eq!(auth, ["c_auth"]);

    let event: Vec<_> = graph
        .analyze("root", ChangeType::EventIncompatible)
        .unwrap()
        .into_iter()
        .filter(|r| r.hops > 0)
        .map(|r| r.component_id)
        .collect();
    assert_eq!(event, ["c_event"]);
}

#[test]
fn equal_risk_competing_paths_prefer_fewer_hops_then_lexicographic_edge_id() {
    let edges = [
        edge("E1", "root", "mid", Strength::Hard),
        edge("E2", "mid", "target_hops", Strength::Hard),
        edge("E9", "root", "target_hops", Strength::Hard),
        edge("E_B", "root", "target_lex", Strength::Hard),
        edge("E_A", "root", "target_lex", Strength::Hard),
    ];
    let graph = ImpactGraph::new(["root", "mid", "target_hops", "target_lex"], &edges);
    let results = graph.analyze("root", ChangeType::Unavailable).unwrap();
    let get = |id| results.iter().find(|r| r.component_id == id).unwrap();

    assert_eq!(get("target_hops").hops, 1);
    assert_eq!(get("target_hops").path, ["E9"]);
    assert_eq!(get("target_lex").hops, 1);
    assert_eq!(get("target_lex").path, ["E_A"]);
}

#[test]
fn missing_edge_stress_shows_bridge_collapse_and_competing_path_downgrade() {
    let build_edges = |omit: &str| -> Vec<Dependency> {
        [
            edge("E_DIRECT", "root", "direct_only", Strength::Hard),
            edge("E_BRIDGE", "root", "mid", Strength::Soft),
            edge("E_DOWN1", "mid", "leaf1", Strength::Hard),
            edge("E_DOWN2", "leaf1", "leaf2", Strength::Hard),
            edge("E_ALT_WEAK", "mid", "competing", Strength::Soft),
            edge("E_STRONG", "root", "competing", Strength::Hard),
        ]
        .into_iter()
        .filter(|e| e.edge_id != omit)
        .collect()
    };
    let nodes = ["root", "direct_only", "mid", "leaf1", "leaf2", "competing"];

    // Baseline with complete edges
    let full = build_edges("");
    let baseline = ImpactGraph::new(nodes, &full)
        .analyze("root", ChangeType::Unavailable)
        .unwrap();
    fn find_exp<'a>(
        res: &'a [wb_core_engine::ps04::Exposure],
        id: &str,
    ) -> Option<&'a wb_core_engine::ps04::Exposure> {
        res.iter().find(|r| r.component_id == id)
    }
    assert_eq!(baseline.iter().filter(|r| r.hops > 0).count(), 5);
    assert_eq!(find_exp(&baseline, "competing").unwrap().risk, Risk::High);
    assert_eq!(find_exp(&baseline, "competing").unwrap().hops, 1);

    // 1. Remove direct edge -> direct_only disappears completely (false negative)
    let without_direct = build_edges("E_DIRECT");
    let res_no_direct = ImpactGraph::new(nodes, &without_direct)
        .analyze("root", ChangeType::Unavailable)
        .unwrap();
    assert!(find_exp(&res_no_direct, "direct_only").is_none());
    assert_eq!(res_no_direct.iter().filter(|r| r.hops > 0).count(), 4);

    // 2. Remove bridge edge E_BRIDGE -> mid, leaf1, leaf2 all vanish; competing stays High via E_STRONG
    let without_bridge = build_edges("E_BRIDGE");
    let res_no_bridge = ImpactGraph::new(nodes, &without_bridge)
        .analyze("root", ChangeType::Unavailable)
        .unwrap();
    assert_eq!(res_no_bridge.iter().filter(|r| r.hops > 0).count(), 2);
    assert!(find_exp(&res_no_bridge, "mid").is_none());
    assert!(find_exp(&res_no_bridge, "leaf1").is_none());
    assert!(find_exp(&res_no_bridge, "leaf2").is_none());
    assert_eq!(
        find_exp(&res_no_bridge, "competing").unwrap().risk,
        Risk::High
    );

    // 3. Remove E_STRONG -> competing remains exposed via weaker/longer E_BRIDGE -> E_ALT_WEAK (Degraded, 2 hops)
    let without_strong = build_edges("E_STRONG");
    let res_no_strong = ImpactGraph::new(nodes, &without_strong)
        .analyze("root", ChangeType::Unavailable)
        .unwrap();
    assert_eq!(res_no_strong.iter().filter(|r| r.hops > 0).count(), 5);
    let comp = find_exp(&res_no_strong, "competing").unwrap();
    assert_eq!(comp.risk, Risk::Degraded);
    assert_eq!(comp.hops, 2);
    assert_eq!(comp.path, ["E_BRIDGE", "E_ALT_WEAK"]);
}
